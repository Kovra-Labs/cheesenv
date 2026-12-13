<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  api,
  events,
  type FoundProgram,
  type IndexView,
  type InstallProgress,
  type ManifestView,
  type ModuleView,
  type PathReport,
} from '../api';
import { attempt, errorText, store, toast, trackDownload } from '../store';
import { categoryLabel, fmtBytes } from '../ui';
import AppIcon from '../components/AppIcon.vue';
import CollapseTransition from '../components/CollapseTransition.vue';
import ModuleLogo from '../components/ModuleLogo.vue';

type Filter = 'all' | 'installed';
/** A program found on PATH, with the command that found it. */
type Program = FoundProgram & { command: string };

const { t, locale } = useI18n();
const index = ref<IndexView | null>(null);
const loading = ref(false);
const loadError = ref('');
const query = ref('');
const filter = ref<Filter>('all');
const manifests = reactive<Record<string, ManifestView>>({});
const progress = reactive<Record<string, InstallProgress>>({});
const pending = reactive(new Set<string>());

const uninstallDialog = ref<HTMLDialogElement | null>(null);
const toRemove = ref<{ name: string; version: string } | null>(null);
const deleteData = ref(false);

const vcDialog = ref<HTMLDialogElement | null>(null);
const vcTarget = ref<{ name: string; version: string } | null>(null);
const vcBusy = ref(false);

/** Asks before a module's commands go on the global PATH, and which copy to use when one exists already. */
const pathDialog = ref<HTMLDialogElement | null>(null);
const pathTarget = ref<{ name: string; version: string; commands: string[]; existing: Program[]; fromInstall: boolean } | null>(null);
const pathBusy = ref<'existing' | 'cheesenv' | null>(null);

/** After adding: commands a new terminal still finds elsewhere first. */
const shadowDialog = ref<HTMLDialogElement | null>(null);
const shadowed = ref<{ name: string; programs: Program[] } | null>(null);

const isWindows = computed(() => store.info?.platform.startsWith('windows') ?? false);

let unlisten: UnlistenFn | undefined;

/** The built-in panels (phpMyAdmin, pgAdmin) are installed and updated by the app, not from the hub. */
const modules = computed(() => {
  const all = index.value?.modules ?? [];
  const panels = new Set(all.flatMap((m) => m.companions ?? []));
  return all.filter((m) => !panels.has(m.name));
});
const installedCount = computed(() => modules.value.filter((m) => m.installed.length).length);
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  const matches = (m: ModuleView) =>
    m.name.includes(q) || describe(m).toLowerCase().includes(q) || (m.companions ?? []).some((c) => c.includes(q));
  return modules.value.filter((m) => (filter.value === 'all' || m.installed.length > 0) && (!q || matches(m)));
});

function describe(m: ModuleView) {
  return m.description[locale.value] ?? m.description.en ?? '';
}

const key = (name: string, version: string) => `${name}@${version}`;

function progressText(p: InstallProgress) {
  if (p.stage === 'setup') return t('modules.settingUp');
  const pct = p.total ? ` · ${Math.floor((p.downloaded / p.total) * 100)}%` : '';
  return t('modules.downloading', { p: `${fmtBytes(p.downloaded)}${pct}` });
}

function progressPct(p: InstallProgress) {
  return p.stage === 'download' && p.total ? Math.min(100, (p.downloaded / p.total) * 100) : null;
}

async function load(force = false) {
  loading.value = true;
  loadError.value = '';
  try {
    index.value = await api.registryIndex(force);
    if (force) for (const k of Object.keys(manifests)) delete manifests[k];
  } catch (e) {
    loadError.value = `${t('modules.loadFailed')} ${errorText(e)}`;
  } finally {
    loading.value = false;
  }
  loadManifests();
}

/** Every card lists its versions: their manifests load side by side. */
function loadManifests() {
  for (const m of modules.value) {
    if (!manifests[m.name]) {
      api.registryModule(m.name).then(
        (v) => (manifests[m.name] = v),
        () => {}, // the card keeps its placeholder; an install reports the real problem
      );
    }
  }
}

async function refreshModule(name: string) {
  await load();
  manifests[name] = await api.registryModule(name);
}

/** Windows: asks first when the module needs the missing Visual C++ runtime. */
async function install(name: string, version: string) {
  let manifest = manifests[name];
  if (!manifest) {
    try {
      manifest = manifests[name] = await api.registryModule(name);
    } catch {
      /* the install below reports the real problem */
    }
  }
  if (manifest?.vc_redist_missing) {
    vcTarget.value = { name, version };
    vcDialog.value?.showModal();
    return;
  }
  await installNow(name, version);
}

async function vcChoice(installRedist: boolean) {
  const target = vcTarget.value;
  if (!target) return;
  if (installRedist) {
    vcBusy.value = true;
    const vc = { name: 'vc_redist', version: 'x64', downloaded: 0, total: null };
    trackDownload('vcredist', { ...vc, stage: 'download' });
    const ok = await attempt(() => api.installVcRedist());
    trackDownload('vcredist', { ...vc, stage: ok ? 'done' : 'failed' });
    vcBusy.value = false;
    if (ok) toast(t('modules.vcInstalled'));
  }
  vcDialog.value?.close();
  await installNow(target.name, target.version);
}

/** Copies of the module's commands installed outside CheesEnv, one per program. */
function existingPrograms(report: PathReport): Program[] {
  const seen = new Set<string>();
  return report.commands.flatMap((c) =>
    c.found
      .filter((f) => f.scope !== 'cheesenv' && !seen.has(f.path) && seen.add(f.path))
      .map((f) => ({ ...f, command: c.command })),
  );
}

/**
 * Adding a version's commands to the global PATH: when the computer already
 * has some of them, the user picks which copy terminals use; after an
 * install, the user is asked first in any case.
 */
async function requestPath(name: string, version: string, fromInstall: boolean) {
  const k = key(name, version);
  pending.add(k);
  let existing: Program[] = [];
  try {
    existing = existingPrograms(await api.pathReport(name));
  } catch (e) {
    console.warn('PATH check failed', e); // adding still works; only the choice is skipped
  } finally {
    pending.delete(k);
  }
  if (!existing.length && !fromInstall) {
    await usePath(name, version);
    return;
  }
  pathTarget.value = { name, version, commands: manifests[name]?.commands ?? [], existing, fromInstall };
  pathDialog.value?.showModal();
}

/** Puts the version's commands first on the global PATH, then checks what a new terminal runs. */
async function usePath(name: string, version: string) {
  const k = key(name, version);
  pending.add(k);
  try {
    await api.addToPath(name, version);
    await attempt(async () => (manifests[name] = await api.registryModule(name)));
    const report = await api.pathReport(name).catch(() => null);
    const blocked = report?.commands
      .filter((c) => c.found[0] && c.found[0].scope !== 'cheesenv')
      .map((c) => ({ ...c.found[0], command: c.command }));
    if (blocked?.length) {
      shadowed.value = { name, programs: blocked };
      shadowDialog.value?.showModal();
    } else {
      toast(t('modules.defaultSet', { name, version }));
    }
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    pending.delete(k);
  }
}

async function choosePath(useCheesenv: boolean) {
  const target = pathTarget.value;
  if (!target) return;
  pathBusy.value = useCheesenv ? 'cheesenv' : 'existing';
  if (useCheesenv) {
    await usePath(target.name, target.version);
  } else if (await attempt(() => api.useSystemTools(target.name))) {
    toast(t('modules.keptSystem', { name: target.name, path: target.existing[0]?.path ?? '' }));
    await attempt(async () => (manifests[target.name] = await api.registryModule(target.name)));
  }
  pathBusy.value = null;
  pathDialog.value?.close();
}

async function installNow(name: string, version: string) {
  const k = key(name, version);
  pending.add(k);
  let ok = false;
  try {
    const outcome = await api.installModule(name, version);
    toast(
      outcome.companions.length
        ? t('modules.installedWith', { name, version, companions: outcome.companions.join(', ') })
        : t('modules.installedOk', { name, version }),
    );
    for (const err of outcome.companion_errors) toast(t('modules.companionFailed', { error: err }), 'error');
    await refreshModule(name);
    // Companions changed too: refresh their version lists.
    for (const c of outcome.companions) if (manifests[c]) await attempt(() => refreshModule(c));
    ok = true;
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    pending.delete(k);
    delete progress[k];
  }
  // A module with commands: offer the global PATH, unless the user keeps the system's copy.
  const m = manifests[name];
  if (ok && m?.runtime && !m.uses_system && !m.versions.find((v) => v.version === version)?.default) {
    await requestPath(name, version, true);
  }
}

function askUninstall(name: string, version: string) {
  toRemove.value = { name, version };
  deleteData.value = false;
  uninstallDialog.value?.showModal();
}

async function unsetDefault(name: string, version: string) {
  const k = key(name, version);
  pending.add(k);
  if (await attempt(() => api.setRuntime(name, null))) {
    toast(t('modules.defaultUnset', { name }));
    await attempt(async () => (manifests[name] = await api.registryModule(name)));
  }
  pending.delete(k);
}

async function confirmUninstall() {
  const target = toRemove.value;
  uninstallDialog.value?.close();
  if (!target) return;
  const k = key(target.name, target.version);
  pending.add(k);
  const ok = await attempt(() => api.uninstallModule(target.name, target.version, deleteData.value));
  if (ok) {
    toast(t('modules.uninstalledOk', target));
    await attempt(() => refreshModule(target.name));
  }
  pending.delete(k);
}

onMounted(async () => {
  unlisten = await events.installProgress((p) => {
    if (p.stage === 'download' || p.stage === 'setup') progress[key(p.name, p.version)] = p;
  });
  await load();
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <div class="page">
    <header class="page-head">
      <div>
        <h1>{{ t('modules.title') }}</h1>
        <p>{{ t('modules.subtitle') }}</p>
      </div>
      <button class="btn" :disabled="loading" @click="load(true)">
        <AppIcon name="restart" :class="{ spin: loading }" />{{ t('common.refresh') }}
      </button>
    </header>

    <div class="toolbar">
      <label class="input-icon search">
        <span class="sr-only">{{ t('modules.search') }}</span>
        <AppIcon name="search" />
        <input v-model="query" class="input" type="search" :placeholder="t('modules.search')" />
      </label>
      <div class="row" role="group" :aria-label="t('modules.categories')">
        <button class="chip" :class="{ active: filter === 'all' }" :aria-pressed="filter === 'all'" @click="filter = 'all'">
          {{ t('modules.all') }} <span class="n">{{ modules.length }}</span>
        </button>
        <button
          class="chip"
          :class="{ active: filter === 'installed' }"
          :aria-pressed="filter === 'installed'"
          @click="filter = 'installed'"
        >
          <AppIcon name="check" :size="16" />{{ t('modules.installedFilter') }} <span class="n">{{ installedCount }}</span>
        </button>
      </div>
    </div>

    <Transition name="fade">
      <p v-if="index?.stale" class="alert"><AppIcon name="cloud" />{{ t('modules.stale') }}</p>
    </Transition>
    <div v-if="loadError" class="alert error" role="alert">
      <AppIcon name="alert" />
      <span class="spacer">{{ loadError }}</span>
      <button class="btn sm" @click="load(true)">{{ t('modules.retry') }}</button>
    </div>

    <section v-else-if="loading && !index" class="grid" aria-busy="true">
      <div v-for="i in 6" :key="i" class="card mod sk">
        <div class="mod-row">
          <span class="skeleton sk-tile" />
          <div class="mod-main">
            <span class="skeleton sk-title" />
            <span class="skeleton sk-line short" />
          </div>
        </div>
      </div>
    </section>

    <TransitionGroup v-if="index" tag="section" name="list" class="grid">
      <article v-for="m in filtered" :key="m.name" class="card mod">
        <div class="mod-row">
          <ModuleLogo :name="m.name" :category="m.category" />
          <div class="mod-main">
            <div class="mod-title">
              <h2>{{ m.name }}</h2>
              <span class="hint">{{ categoryLabel(m.category) }}</span>
              <span v-if="m.update_available" class="badge warn">{{ t('modules.updateAvailable') }}</span>
              <span v-else-if="m.installed.length" class="badge ok"><AppIcon name="check" :size="14" />{{ t('modules.isInstalled') }}</span>
              <span v-if="manifests[m.name]?.uses_system" class="badge"><AppIcon name="terminal" :size="14" />{{ t('modules.usesSystem', { name: m.name }) }}</span>
            </div>
            <p class="desc">{{ describe(m) }}</p>
            <div class="meta">
              <span class="badge info mono">{{ t('modules.latest', { v: m.latest }) }}</span>
              <span v-if="m.installed.length" class="badge mono">{{ t('modules.installed', { v: m.installed.join(', ') }) }}</span>
              <span v-if="m.license" class="badge">{{ m.license }}</span>
              <span v-for="c in m.companions ?? []" :key="c" class="badge" :title="t('modules.builtIn')">
                <AppIcon name="external" :size="14" />{{ t('modules.includes', { name: c }) }}
              </span>
            </div>
          </div>
        </div>

        <div class="versions">
          <div v-if="!manifests[m.name]" class="skeleton sk-line" />
          <ul v-else>
            <li v-for="v in manifests[m.name].versions" :key="v.version">
              <div class="v-main">
                <span class="mono v-name">{{ v.version }}</span>
                <span v-if="v.default" class="badge info"><AppIcon name="terminal" :size="14" />{{ t('modules.isDefault') }}</span>
                <span v-else-if="v.installed" class="badge ok"><AppIcon name="check" :size="14" />{{ t('modules.isInstalled') }}</span>
                <span v-else-if="!v.available" class="hint">{{ t('modules.notAvailable') }}</span>
                <span class="v-actions">
                <template v-if="manifests[m.name].runtime && v.installed">
                  <button
                    v-if="v.default"
                    class="btn sm ghost"
                    :disabled="pending.has(key(m.name, v.version))"
                    @click="unsetDefault(m.name, v.version)"
                  >
                    {{ t('modules.unsetDefault') }}
                  </button>
                  <button
                    v-else
                    class="btn sm"
                    :disabled="pending.has(key(m.name, v.version))"
                    @click="requestPath(m.name, v.version, false)"
                  >
                    <AppIcon
                      :name="pending.has(key(m.name, v.version)) ? 'restart' : 'terminal'"
                      :size="16"
                      :class="{ spin: pending.has(key(m.name, v.version)) }"
                    />{{ pending.has(key(m.name, v.version)) ? t('modules.checkingPath') : t('modules.makeDefault') }}
                  </button>
                </template>
                <button
                  v-if="v.installed"
                  class="btn sm danger"
                  :disabled="pending.has(key(m.name, v.version))"
                  @click="askUninstall(m.name, v.version)"
                >
                  <AppIcon name="trash" :size="16" />{{ t('common.uninstall') }}
                </button>
                <button
                  v-else-if="v.available"
                  class="btn sm primary"
                  :disabled="pending.has(key(m.name, v.version))"
                  @click="install(m.name, v.version)"
                >
                  <AppIcon
                    :name="pending.has(key(m.name, v.version)) ? 'restart' : 'download'"
                    :size="16"
                    :class="{ spin: pending.has(key(m.name, v.version)) }"
                  />
                  {{ pending.has(key(m.name, v.version)) ? t('modules.installing') : t('common.install') }}
                </button>
                </span>
              </div>
              <CollapseTransition>
                <div v-if="progress[key(m.name, v.version)]" class="prog">
                  <div class="bar" :class="{ indeterminate: progressPct(progress[key(m.name, v.version)]) === null }">
                    <span :style="{ width: `${progressPct(progress[key(m.name, v.version)]) ?? 0}%` }" />
                  </div>
                  <span class="hint mono">{{ progressText(progress[key(m.name, v.version)]) }}</span>
                </div>
              </CollapseTransition>
            </li>
          </ul>
          <p v-if="manifests[m.name]?.runtime" class="hint runtime-hint">
            <AppIcon name="info" :size="16" />
            <span>{{ t('modules.runtimeHint') }} <RouterLink to="/settings#terminal">{{ t('modules.pathHelp') }}</RouterLink></span>
          </p>
        </div>
      </article>
    </TransitionGroup>
    <div v-if="index && !filtered.length" class="card empty">
      <span class="empty-icon"><AppIcon name="search" :size="28" /></span>
      <p>{{ t('modules.empty') }}</p>
    </div>

    <p v-if="index" class="hint mono foot">
      {{ index.platform }} · {{ t('modules.fetchedAt', { t: new Date(index.fetched_at * 1000).toLocaleString(locale) }) }}
    </p>

    <dialog ref="uninstallDialog" class="dialog" @close="toRemove = null">
      <form method="dialog" class="dialog-body" @submit.prevent="confirmUninstall">
        <div class="dialog-head">
          <span class="tile"><AppIcon name="trash" :size="22" /></span>
          <div>
            <h2>{{ t('modules.confirmUninstall', toRemove ?? { name: '', version: '' }) }}</h2>
            <p>{{ t('modules.confirmUninstallHint') }}</p>
          </div>
        </div>
        <label class="check">
          <input v-model="deleteData" type="checkbox" />
          <span>{{ t('modules.deleteData') }}</span>
        </label>
        <div class="dialog-actions">
          <button type="button" class="btn" @click="uninstallDialog?.close()">{{ t('common.cancel') }}</button>
          <button type="submit" class="btn danger solid"><AppIcon name="trash" />{{ t('common.uninstall') }}</button>
        </div>
      </form>
    </dialog>

    <dialog ref="vcDialog" class="dialog" @close="vcTarget = null" @cancel="vcBusy && $event.preventDefault()">
      <form method="dialog" class="dialog-body" @submit.prevent="vcChoice(true)">
        <div class="dialog-head">
          <span class="tile"><AppIcon name="shield" :size="22" /></span>
          <div>
            <h2>{{ t('modules.vcTitle', { name: vcTarget?.name ?? '' }) }}</h2>
            <p>{{ t('modules.vcText', { name: vcTarget?.name ?? '' }) }}</p>
          </div>
        </div>
        <div class="dialog-actions">
          <button type="button" class="btn" :disabled="vcBusy" @click="vcDialog?.close()">{{ t('common.cancel') }}</button>
          <button type="button" class="btn" :disabled="vcBusy" @click="vcChoice(false)">{{ t('modules.vcSkip') }}</button>
          <button type="submit" class="btn primary" :disabled="vcBusy">
            <AppIcon :name="vcBusy ? 'restart' : 'download'" :class="{ spin: vcBusy }" />
            {{ vcBusy ? t('modules.vcInstalling') : t('modules.vcInstall') }}
          </button>
        </div>
      </form>
    </dialog>

    <dialog ref="pathDialog" class="dialog path-dialog" @close="pathTarget = null" @cancel="pathBusy && $event.preventDefault()">
      <form method="dialog" class="dialog-body" @submit.prevent="choosePath(true)">
        <div class="dialog-head">
          <span class="tile"><AppIcon name="terminal" :size="22" /></span>
          <div>
            <h2>{{ t('modules.pathTitle', { name: pathTarget?.name ?? '', version: pathTarget?.version ?? '' }) }}</h2>
            <p>{{ t('modules.pathText', { commands: pathTarget?.commands.join(', ') ?? '' }) }}</p>
          </div>
        </div>
        <template v-if="pathTarget?.existing.length">
          <p>{{ t('modules.pathExisting', { name: pathTarget.name }) }}</p>
          <ul class="programs">
            <li v-for="p in pathTarget.existing" :key="p.path">
              <span class="mono cmd">{{ p.command }}</span>
              <code class="mono path">{{ p.path }}</code>
              <span v-if="p.version" class="hint mono">{{ p.version }}</span>
              <span v-if="p.takes_priority" class="badge warn">{{ t('modules.pathSystemFirst') }}</span>
            </li>
          </ul>
          <p class="hint">{{ t('modules.pathExistingHint') }}</p>
        </template>
        <p class="hint">{{ t('modules.pathFolder') }} <code class="mono">{{ store.info?.bin_dir }}</code></p>
        <div class="dialog-actions">
          <button v-if="pathTarget?.fromInstall" type="button" class="btn" :disabled="!!pathBusy" @click="pathDialog?.close()">
            {{ t('modules.pathLater') }}
          </button>
          <button v-else type="button" class="btn" :disabled="!!pathBusy" @click="pathDialog?.close()">{{ t('common.cancel') }}</button>
          <button v-if="pathTarget?.existing.length" type="button" class="btn" :disabled="!!pathBusy" @click="choosePath(false)">
            <AppIcon v-if="pathBusy === 'existing'" name="restart" class="spin" />{{ t('modules.useExisting') }}
          </button>
          <button type="submit" class="btn primary" :disabled="!!pathBusy">
            <AppIcon :name="pathBusy === 'cheesenv' ? 'restart' : 'terminal'" :class="{ spin: pathBusy === 'cheesenv' }" />
            {{ pathTarget?.existing.length ? t('modules.useCheesenv') : t('modules.makeDefault') }}
          </button>
        </div>
      </form>
    </dialog>

    <dialog ref="shadowDialog" class="dialog path-dialog" @close="shadowed = null">
      <form method="dialog" class="dialog-body">
        <div class="dialog-head">
          <span class="tile"><AppIcon name="alert" :size="22" /></span>
          <div>
            <h2>{{ t('modules.shadowTitle', { name: shadowed?.name ?? '' }) }}</h2>
            <p>{{ t('modules.shadowText') }}</p>
          </div>
        </div>
        <ul class="programs">
          <li v-for="p in shadowed?.programs ?? []" :key="p.command">
            <span class="mono cmd">{{ p.command }}</span>
            <code class="mono path">{{ p.path }}</code>
          </li>
        </ul>
        <p class="hint">{{ isWindows ? t('modules.shadowWindows') : t('modules.shadowUnix') }}</p>
        <div class="dialog-actions">
          <button v-if="isWindows" type="button" class="btn" @click="attempt(() => api.openEnvEditor())">
            <AppIcon name="external" />{{ t('modules.openEnvEditor') }}
          </button>
          <button type="submit" class="btn primary">{{ t('common.close') }}</button>
        </div>
      </form>
    </dialog>
  </div>
</template>

<style scoped>
.toolbar {
  display: grid;
  gap: 14px;
}

.search {
  max-width: 440px;
}

.grid {
  display: grid;
  gap: 12px;
}

.mod {
  display: grid;
  gap: 12px;
  padding: 16px 20px;
}

.mod-row {
  display: flex;
  align-items: center;
  gap: 16px;
}

.mod-main {
  display: grid;
  gap: 6px;
  flex: 1;
  min-width: 0;
}

.mod-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 10px;
}

.mod-title .hint {
  font-size: 12.5px;
}

.mod:hover {
  border-color: var(--line-strong);
  box-shadow: var(--shadow-md);
}

.desc {
  color: var(--ink-2);
}

.meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.versions {
  border-top: 1px solid var(--line);
}

.versions ul {
  list-style: none;
  margin: 0;
  padding: 6px 0 0;
}

.versions li {
  padding: 10px 0;
}

.versions li + li {
  border-top: 1px dashed var(--line);
}

.v-main {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  min-height: 36px;
}

.v-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
  margin-left: auto;
}

.v-name {
  font-size: 14px;
  font-weight: 600;
}



.path-dialog {
  width: min(620px, calc(100vw - 32px));
}

.path-dialog .dialog-body > * {
  min-width: 0;
}

.path-dialog .dialog-actions {
  flex-wrap: wrap;
}

.programs {
  display: grid;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.programs li {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  background: var(--surface-2);
}

.programs .cmd {
  font-weight: 600;
}

.programs .path {
  overflow-wrap: anywhere;
}

.runtime-hint {
  display: flex;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--surface-2);
}

.runtime-hint .icon {
  flex: none;
  margin-top: 2px;
}

.prog {
  display: grid;
  gap: 6px;
  padding-top: 10px;
}

.foot {
  font-size: 12px;
}

.sk {
  pointer-events: none;
}

.sk-tile {
  width: 44px;
  height: 44px;
  border-radius: 12px;
}

.sk-title {
  width: 40%;
  height: 18px;
}

.sk-line {
  height: 14px;
}

.sk-line.short {
  width: 60%;
}
</style>
