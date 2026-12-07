<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { useRouter } from 'vue-router';
import { api, isAppError, type Project, type ProjectKind, type ProjectSetup, type ProjectsView, type RuntimeVersion } from '../api';
import { attempt, errorText, reloadServices, toast } from '../store';
import AppIcon from '../components/AppIcon.vue';
import ModuleLogo from '../components/ModuleLogo.vue';

const { t } = useI18n();
const router = useRouter();
const view = ref<ProjectsView | null>(null);
const loading = ref(false);
const syncingHosts = ref(false);
const showManual = ref(false);
const createDialog = ref<HTMLDialogElement | null>(null);
const newName = ref('');
const newKind = ref<ProjectKind>('static');
/** Release line; '' = the default version. */
const newRuntime = ref('');
const newPort = ref<number | null>(null);
const creating = ref(false);
const saving = ref<string | null>(null);

const KINDS: ProjectKind[] = ['static', 'php', 'node', 'python'];
const RUNTIME_OF: Record<ProjectKind, RuntimeVersion['name'] | null> = { static: null, php: 'php', node: 'node', python: 'python' };
const DEFAULT_PORT: Record<ProjectKind, number> = { static: 3000, php: 3000, node: 3000, python: 8000 };
const RUN_CMD: Record<ProjectKind, string> = { static: '', php: '', node: 'npm run dev', python: 'python app.py' };
const RUNTIME_NAME: Record<RuntimeVersion['name'], string> = { php: 'PHP', node: 'Node.js', python: 'Python' };

const isProxied = (kind: ProjectKind) => kind === 'node' || kind === 'python';
const runtimeName = (kind: ProjectKind) => {
  const r = RUNTIME_OF[kind];
  return r ? RUNTIME_NAME[r] : '';
};
/** Installed versions of a kind's runtime, one per release line (the newest of each). */
const linesOf = (kind: ProjectKind) =>
  (view.value?.runtimes ?? [])
    .filter((r) => r.name === RUNTIME_OF[kind])
    .filter((r, i, all) => all.findIndex((x) => x.line === r.line) === i);
const defaultOf = (kind: ProjectKind) => view.value?.runtimes.find((r) => r.name === RUNTIME_OF[kind] && r.default) ?? null;
/** Its runtime is installed (static sites need none). */
const available = (kind: ProjectKind) => !RUNTIME_OF[kind] || linesOf(kind).length > 0;
const validPort = (port: number | null) => port !== null && Number.isInteger(port) && port >= 1024 && port <= 65535;

/** The kind's usual port, past the ones other projects use. */
function suggestPort(kind: ProjectKind, except?: string) {
  const used = new Set((view.value?.projects ?? []).filter((p) => p.name !== except).map((p) => p.port));
  let port = DEFAULT_PORT[kind];
  while (used.has(port)) port++;
  return port;
}

watch(newKind, (kind) => {
  newRuntime.value = '';
  newPort.value = isProxied(kind) ? suggestPort(kind) : null;
});

const enablingHttps = ref(false);
const browserHint = ref(false);
const grantingPorts = ref<string | null>(null);

const LABEL = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/;
const nameValid = computed(() => LABEL.test(newName.value));
const newValid = computed(
  () => nameValid.value && available(newKind.value) && (!isProxied(newKind.value) || validPort(newPort.value)),
);

const servers = computed(() => view.value?.servers ?? []);
const readyServers = computed(() => servers.value.filter((s) => s.vhosts));
const outdated = computed(() => servers.value.filter((s) => !s.vhosts));
/** The server `open_project` uses: the first running one with vhost support. */
const serving = computed(() => readyServers.value.find((s) => s.running) ?? null);
const hasDomains = computed(() => view.value?.projects.some((p) => p.domain) ?? false);
const phps = computed(() => view.value?.php ?? []);
const usesPhp = computed(() => view.value?.projects.some((p) => p.kind === 'php') ?? false);
/** PHP versions projects use that are stopped while a web server serves them. */
const stoppedPhp = computed(() => {
  if (!serving.value) return [];
  const used = new Set(view.value?.projects.map((p) => p.php));
  return phps.value.filter((p) => used.has(p.id) && !p.running);
});
/** Linux nginx still on 8080 because it may not bind ports 80/443. */
const lowPortServers = computed(() => readyServers.value.filter((s) => s.low_ports === false));
const tlsReady = computed(() => !!view.value?.tls.enabled && view.value.tls.trusted);

async function load() {
  loading.value = true;
  try {
    view.value = await api.syncProjects();
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    loading.value = false;
  }
}

async function syncHosts() {
  syncingHosts.value = true;
  try {
    await api.syncHosts();
    toast(t('projects.hostsSynced'));
    await load();
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    syncingHosts.value = false;
  }
}

function openCreate() {
  newName.value = '';
  newKind.value = 'static';
  newRuntime.value = '';
  newPort.value = null;
  createDialog.value?.showModal();
}

async function create() {
  if (!newValid.value || creating.value) return;
  creating.value = true;
  const kind = newKind.value;
  try {
    view.value = await api.createProject(newName.value, {
      kind,
      runtime: RUNTIME_OF[kind] ? newRuntime.value || null : null,
      port: isProxied(kind) ? newPort.value : null,
    });
    createDialog.value?.close();
    toast(isProxied(kind) ? t('projects.createdApp', { name: newName.value, cmd: RUN_CMD[kind] }) : t('projects.created', { name: newName.value }));
    if (kind === 'php') await reloadServices();
    // The user just asked for this domain: register it right away (one admin prompt).
    if (!view.value.hosts_synced) await syncHosts();
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    creating.value = false;
  }
}

/** Saves a project's setup with `patch` applied; a new kind starts on its default version. */
async function update(p: Project, patch: Partial<ProjectSetup>) {
  const kind = patch.kind ?? p.kind;
  const setup: ProjectSetup = {
    kind,
    // A chosen line that is no longer installed falls back to the default.
    runtime: kind !== p.kind || p.runtime_missing ? null : p.runtime_line,
    port: isProxied(kind) ? (p.port ?? suggestPort(kind, p.name)) : null,
    ...patch,
  };
  saving.value = p.name;
  try {
    view.value = await api.setProject(p.name, setup);
    toast(t('projects.updated', { name: p.name }));
    await reloadServices();
  } catch (e) {
    toast(errorText(e), 'error');
    await load();
  } finally {
    saving.value = null;
  }
}

function changePort(p: Project, input: HTMLInputElement) {
  const port = input.valueAsNumber;
  if (port === p.port) return;
  if (!validPort(port)) {
    input.value = String(p.port ?? '');
    toast(t('projects.portInvalid'), 'error');
    return;
  }
  void update(p, { port });
}

async function enableHttps() {
  enablingHttps.value = true;
  try {
    const trust = await api.enableHttps();
    browserHint.value = trust.tool_missing;
    toast(trust.imported ? t('projects.httpsBrowsersDone', { count: trust.imported }) : t('projects.httpsEnabled'));
    await load();
  } catch (e) {
    toast(errorText(e), 'error');
    await load();
  } finally {
    enablingHttps.value = false;
  }
}

async function enableLowPorts(id: string, name: string) {
  grantingPorts.value = id;
  try {
    await api.enableLowPorts(id);
    toast(t('projects.lowPortsDone', { name }));
    await reloadServices();
    await load();
  } catch (e) {
    toast(errorText(e), 'error');
  } finally {
    grantingPorts.value = null;
  }
}

async function startServer(id: string) {
  if (await attempt(() => api.startService(id))) {
    await reloadServices();
    await load();
  }
}

const openTerminal = (name: string) => router.push({ name: 'terminal', query: { project: name } });

async function openEditor(name: string) {
  try {
    await api.openInEditor(name);
  } catch (e) {
    const failed = isAppError(e) && e.code === 'SPAWN';
    toast(failed ? t('projects.editorFailed', { name: view.value?.editor ?? '' }) : errorText(e), 'error');
  }
}

const copyLines = () =>
  attempt(async () => {
    await navigator.clipboard.writeText((view.value?.hosts_lines ?? []).join('\n') + '\n');
    toast(t('services.copied'));
  });

onMounted(load);
</script>

<template>
  <div class="page">
    <header class="page-head">
      <div>
        <h1>{{ t('projects.title') }}</h1>
        <p>{{ t('projects.subtitle') }}</p>
      </div>
      <div class="row">
        <button class="btn lg" @click="attempt(() => api.openFolder('www'))">
          <AppIcon name="folder" />{{ t('dashboard.openWww') }}
        </button>
        <button class="btn lg icon-only" :disabled="loading" :title="t('common.refresh')" :aria-label="t('common.refresh')" @click="load">
          <AppIcon name="restart" :class="{ spin: loading }" />
        </button>
        <button class="btn lg primary" @click="openCreate"><AppIcon name="folder" />{{ t('projects.new') }}</button>
      </div>
    </header>

    <template v-if="view">
      <div v-if="!servers.length" class="alert info">
        <AppIcon name="info" />
        <span class="spacer">{{ t('projects.noServer') }}</span>
        <RouterLink class="btn sm" to="/modules">{{ t('dashboard.browse') }}</RouterLink>
      </div>
      <div v-for="s in outdated" :key="s.id" class="alert">
        <AppIcon name="alert" />
        <span class="spacer">{{ t('projects.oldTemplate', { name: s.name, version: s.version }) }}</span>
        <RouterLink class="btn sm" to="/modules">{{ t('dashboard.browse') }}</RouterLink>
      </div>
      <div v-if="readyServers.length && !serving" class="alert info">
        <AppIcon name="info" />
        <span class="spacer">{{ t('projects.notRunning') }}</span>
        <button v-for="s in readyServers" :key="s.id" class="btn sm" @click="startServer(s.id)">
          <AppIcon name="play" />{{ t('projects.startServer', { name: s.name }) }}
        </button>
      </div>
      <div v-for="p in stoppedPhp" :key="p.id" class="alert info">
        <AppIcon name="info" />
        <span class="spacer">{{ t('projects.phpStopped', { version: p.version }) }}</span>
        <button class="btn sm" @click="startServer(p.id)"><AppIcon name="play" />{{ t('projects.startPhp', { version: p.version }) }}</button>
      </div>
      <div v-for="s in lowPortServers" :key="`low-${s.id}`" class="alert info">
        <AppIcon name="info" />
        <span class="spacer">{{ t('projects.lowPorts', { name: s.name, port: s.port }) }}</span>
        <button class="btn sm" :disabled="grantingPorts !== null" @click="enableLowPorts(s.id, s.name)">
          <AppIcon :name="grantingPorts === s.id ? 'restart' : 'shield'" :class="{ spin: grantingPorts === s.id }" />
          {{ grantingPorts === s.id ? t('projects.hostsSyncing') : t('projects.lowPortsEnable') }}
        </button>
      </div>
      <div v-if="servers.length && usesPhp && !phps.length" class="alert info">
        <AppIcon name="info" />
        <span>{{ t('projects.noPhp') }}</span>
      </div>

      <div v-if="hasDomains && !view.hosts_synced" class="card hosts">
        <div class="row">
          <span class="tile warn"><AppIcon name="shield" /></span>
          <p class="spacer">{{ t('projects.hostsMissing') }}</p>
          <button class="btn" :aria-expanded="showManual" @click="showManual = !showManual">{{ t('projects.hostsManual') }}</button>
          <button class="btn primary" :disabled="syncingHosts" @click="syncHosts">
            <AppIcon :name="syncingHosts ? 'restart' : 'shield'" :class="{ spin: syncingHosts }" />
            {{ syncingHosts ? t('projects.hostsSyncing') : t('projects.hostsSync') }}
          </button>
        </div>
        <div v-if="showManual" class="manual">
          <p class="hint">{{ t('projects.hostsManualHint', { file: view.hosts_file }) }}</p>
          <div class="code-row">
            <pre class="mono">{{ view.hosts_lines.join('\n') }}</pre>
            <button class="btn sm" @click="copyLines"><AppIcon name="copy" />{{ t('services.copy') }}</button>
          </div>
        </div>
      </div>

      <div v-if="readyServers.length && !tlsReady" class="card tls">
        <div class="row">
          <span class="tile https"><AppIcon name="lock" /></span>
          <div class="spacer">
            <strong>{{ t('projects.httpsTitle') }}</strong>
            <p class="hint">{{ view.tls.enabled ? t('projects.httpsUntrusted') : t('projects.httpsOff') }}</p>
          </div>
          <button class="btn primary" :disabled="enablingHttps" @click="enableHttps">
            <AppIcon :name="enablingHttps ? 'restart' : 'shield'" :class="{ spin: enablingHttps }" />
            {{ enablingHttps ? t('projects.hostsSyncing') : view.tls.enabled ? t('projects.httpsTrust') : t('projects.httpsEnable') }}
          </button>
        </div>
      </div>
      <div v-if="browserHint" class="alert">
        <AppIcon name="alert" />
        <span class="spacer">{{ t('projects.httpsBrowsers') }}</span>
      </div>

      <p v-if="serving" class="hint">
        {{
          serving.https_port
            ? t('projects.servedByHttps', { name: serving.name, port: serving.port, https: serving.https_port })
            : t('projects.servedBy', { name: serving.name, port: serving.port })
        }}
      </p>

      <TransitionGroup v-if="view.projects.length" tag="section" name="list" class="list">
        <article v-for="p in view.projects" :key="p.name" class="card project">
          <ModuleLogo :name="p.kind" category="web-server" />
          <div class="project-info">
            <div class="title">
              <h3>{{ p.domain ?? p.name }}</h3>
              <span v-if="p.doc_root !== p.path && !isProxied(p.kind)" class="badge info mono" :title="t('projects.publicRootHint')">
                {{ t('projects.publicRoot') }}
              </span>
            </div>
            <p v-if="p.domain" class="hint mono path">{{ p.path }}</p>
            <p v-else class="bad-name">{{ t('projects.invalidName') }}</p>
            <div v-if="p.domain" class="setup">
              <label class="pick">
                <span class="label">{{ t('projects.kind') }}</span>
                <select
                  class="select"
                  :value="p.kind"
                  :disabled="saving === p.name"
                  :title="p.kind_set ? undefined : t('projects.kindDetected')"
                  @change="update(p, { kind: ($event.target as HTMLSelectElement).value as ProjectKind })"
                >
                  <option v-for="k in KINDS" :key="k" :value="k" :disabled="k !== p.kind && !available(k)">
                    {{ t(`projects.kinds.${k}`) }}{{ available(k) ? '' : ` (${t('projects.notInstalled')})` }}
                  </option>
                </select>
              </label>
              <label v-if="RUNTIME_OF[p.kind] && linesOf(p.kind).length" class="pick">
                <span class="label">{{ runtimeName(p.kind) }}</span>
                <select
                  class="select"
                  :value="p.runtime_missing ? '' : (p.runtime_line ?? '')"
                  :disabled="saving === p.name"
                  @change="update(p, { runtime: ($event.target as HTMLSelectElement).value || null })"
                >
                  <option value="">{{ t('projects.runtimeDefault', { version: defaultOf(p.kind)?.version ?? '' }) }}</option>
                  <option v-for="r in linesOf(p.kind)" :key="r.line" :value="r.line">{{ runtimeName(p.kind) }} {{ r.version }}</option>
                </select>
              </label>
              <label v-if="isProxied(p.kind)" class="pick">
                <span class="label">{{ t('projects.port') }}</span>
                <input
                  class="input mono port"
                  type="number"
                  min="1024"
                  max="65535"
                  :value="p.port ?? ''"
                  :disabled="saving === p.name"
                  @change="changePort(p, $event.target as HTMLInputElement)"
                />
              </label>
            </div>
            <p v-if="p.domain && !available(p.kind)" class="bad-name">
              {{ t('projects.runtimeNotInstalled', { name: runtimeName(p.kind) }) }}
              <RouterLink to="/modules">{{ t('dashboard.browse') }}</RouterLink>
            </p>
            <p v-else-if="p.runtime_missing" class="bad-name">
              {{ t('projects.runtimeMissing', { name: runtimeName(p.kind), line: p.runtime_line }) }}
            </p>
            <p v-if="p.domain && isProxied(p.kind) && p.port" class="hint">
              {{ t('projects.proxyHint', { domain: p.domain, port: p.port }) }}
              <code class="mono">{{ RUN_CMD[p.kind] }}</code>
            </p>
          </div>
          <div class="row actions">
            <button class="btn" @click="openTerminal(p.name)"><AppIcon name="terminal" />{{ t('nav.terminal') }}</button>
            <button
              class="btn"
              :disabled="!view.editor"
              :title="view.editor ? t('projects.editorOpen', { name: view.editor }) : t('projects.editorNone')"
              @click="openEditor(p.name)"
            >
              <AppIcon name="code" />{{ t('projects.editor') }}
            </button>
            <button class="btn" @click="attempt(() => api.openFolder('project', p.name))">
              <AppIcon name="folder" />{{ t('common.folder') }}
            </button>
            <button
              class="btn primary"
              :disabled="!p.domain || !serving"
              :title="!serving ? t('projects.notRunning') : undefined"
              @click="attempt(() => api.openProject(p.name))"
            >
              <AppIcon name="external" />{{ t('projects.openSite') }}
            </button>
          </div>
        </article>
      </TransitionGroup>
      <div v-else class="card empty">
        <span class="empty-icon"><AppIcon name="folder" :size="30" /></span>
        <strong>{{ t('projects.empty') }}</strong>
        <p>{{ t('projects.emptyHint') }}</p>
        <button class="btn lg primary" @click="openCreate"><AppIcon name="folder" />{{ t('projects.new') }}</button>
      </div>
    </template>
    <div v-else-if="loading" class="list" aria-hidden="true">
      <div v-for="i in 3" :key="i" class="skeleton" style="height: 84px" />
    </div>

    <dialog ref="createDialog" class="dialog create" :aria-label="t('projects.newTitle')">
      <form method="dialog" class="dialog-body" @submit.prevent="create">
        <div class="dialog-head">
          <span class="tile new"><AppIcon name="folder" :size="22" /></span>
          <div>
            <h2>{{ t('projects.newTitle') }}</h2>
            <p>{{ t('projects.newHint', { domain: `${nameValid ? newName : 'my-app'}.test` }) }}</p>
          </div>
        </div>
        <label class="field">
          <span class="label">{{ t('projects.name') }}</span>
          <input
            v-model.trim="newName"
            class="input mono"
            autocomplete="off"
            spellcheck="false"
            maxlength="63"
            required
            :aria-invalid="newName.length > 0 && !nameValid"
            aria-describedby="project-name-hint"
            @input="newName = newName.toLowerCase()"
          />
          <span id="project-name-hint" class="hint" :class="{ invalid: newName.length > 0 && !nameValid }">
            {{ t('projects.namePattern') }}
          </span>
        </label>
        <fieldset class="field kinds">
          <legend class="label">{{ t('projects.kind') }}</legend>
          <label v-for="k in KINDS" :key="k" class="kind" :class="{ active: newKind === k, off: !available(k) }">
            <input v-model="newKind" type="radio" name="project-kind" :value="k" :disabled="!available(k)" />
            <ModuleLogo :name="k" category="web-server" />
            <span class="kind-text">
              <strong>{{ t(`projects.kinds.${k}`) }}</strong>
              <span class="hint">{{ available(k) ? t(`projects.kindHints.${k}`) : t('projects.notInstalled') }}</span>
            </span>
          </label>
        </fieldset>
        <p v-if="KINDS.some((k) => !available(k))" class="hint">
          {{ t('projects.moreKinds') }} <RouterLink to="/modules" @click="createDialog?.close()">{{ t('dashboard.browse') }}</RouterLink>
        </p>
        <div v-if="RUNTIME_OF[newKind] || isProxied(newKind)" class="row options">
          <label v-if="RUNTIME_OF[newKind] && linesOf(newKind).length" class="field spacer">
            <span class="label">{{ t('projects.version') }}</span>
            <select v-model="newRuntime" class="select">
              <option value="">{{ t('projects.runtimeDefault', { version: defaultOf(newKind)?.version ?? '' }) }}</option>
              <option v-for="r in linesOf(newKind)" :key="r.line" :value="r.line">{{ runtimeName(newKind) }} {{ r.version }}</option>
            </select>
          </label>
          <label v-if="isProxied(newKind)" class="field">
            <span class="label">{{ t('projects.port') }}</span>
            <input
              v-model.number="newPort"
              class="input mono port"
              type="number"
              min="1024"
              max="65535"
              required
              :aria-invalid="!validPort(newPort)"
            />
          </label>
        </div>
        <p v-if="isProxied(newKind) && validPort(newPort)" class="hint">
          {{ t('projects.proxyHint', { domain: `${nameValid ? newName : 'my-app'}.test`, port: newPort }) }}
          <code class="mono">{{ RUN_CMD[newKind] }}</code>
        </p>
        <div class="dialog-actions">
          <button type="button" class="btn" @click="createDialog?.close()">{{ t('common.cancel') }}</button>
          <button type="submit" class="btn primary" :disabled="!newValid || creating">
            <AppIcon :name="creating ? 'restart' : 'check'" :class="{ spin: creating }" />{{ t('projects.create') }}
          </button>
        </div>
      </form>
    </dialog>
  </div>
</template>

<style scoped>
.list {
  display: grid;
  gap: 14px;
  container-type: inline-size;
}

/* Actions sit under the project details, and beside them once the card is
   wide enough that the details keep room for the path and PHP picker. */
.project {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: center;
  gap: 14px 16px;
  padding: 18px 20px;
}

.actions {
  grid-column: 2;
}

.actions .primary {
  margin-left: auto;
}

@container (min-width: 980px) {
  .project {
    grid-template-columns: auto minmax(0, 1fr) auto;
  }

  .actions {
    grid-column: auto;
  }
}

.project:hover {
  box-shadow: var(--shadow-md);
}

.project-info {
  display: grid;
  gap: 4px;
  flex: 1;
  min-width: 0;
}

.title {
  display: flex;
  align-items: center;
  gap: 10px;
}

.path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bad-name {
  color: var(--warn);
  font-size: 13.5px;
}

.setup {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  margin-top: 4px;
}

.pick {
  display: flex;
  align-items: center;
  gap: 8px;
}

.pick .label {
  color: var(--ink-2);
  font-size: 13px;
  font-weight: 600;
}

.pick .select,
.pick .input {
  height: 32px;
  padding: 0 8px;
  font-size: 13px;
}

.input.port {
  width: 96px;
}

.dialog.create {
  width: min(560px, calc(100vw - 32px));
}

.kinds {
  grid-template-columns: repeat(2, minmax(0, 1fr));
  margin: 0;
  padding: 0;
  border: 0;
}

.kinds legend {
  margin-bottom: 8px;
  padding: 0;
}

.kind {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border: 1px solid var(--line-strong);
  border-radius: var(--radius);
  cursor: pointer;
}

.kind input {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.kind:hover {
  border-color: var(--ink-3);
}

.kind.active {
  border-color: var(--primary);
  box-shadow: 0 0 0 3px var(--ring);
}

.kind:has(input:focus-visible) {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.kind.off {
  opacity: 0.55;
  cursor: not-allowed;
}

.kind-text {
  display: grid;
  gap: 2px;
  min-width: 0;
}

.options {
  align-items: flex-end;
  gap: 12px;
}

code.mono {
  padding: 1px 6px;
  border-radius: 6px;
  background: var(--surface-2);
  font-size: 12.5px;
}

.tls {
  padding: 16px 18px;
}

.tile.https {
  background: var(--primary-soft);
  color: var(--primary-text);
}

.hosts {
  display: grid;
  gap: 14px;
  padding: 16px 18px;
  border-color: color-mix(in srgb, var(--warn) 35%, var(--line));
}

.tile.warn {
  background: var(--warn-soft);
  color: var(--warn);
}

.dialog-head .tile.new {
  background: var(--primary-soft);
  color: var(--primary-text);
}

.manual {
  display: grid;
  gap: 8px;
}

.code-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}

.code-row pre {
  flex: 1;
  margin: 0;
  padding: 12px 14px;
  border-radius: var(--radius);
  background: var(--code-bg);
  color: var(--code-ink);
  font-size: 13px;
  overflow-x: auto;
}

.hint.invalid {
  color: var(--danger);
}

</style>
