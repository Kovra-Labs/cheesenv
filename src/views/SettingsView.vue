<script setup lang="ts">
import logoUrl from '../assets/logo.webp';
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue';
import { useRoute } from 'vue-router';
import type { UnlistenFn } from '@tauri-apps/api/event';
import { useI18n } from 'vue-i18n';
import { api, events, type Editor, type GlobalPath, type Settings } from '../api';
import { applySettings, attempt, store, toast, toastError } from '../store';
import AppIcon, { type IconName } from '../components/AppIcon.vue';
import ChangelogList from '../components/ChangelogList.vue';
import ChangelogDialog from '../components/ChangelogDialog.vue';
import { history, localizedNotes, parseChangelog, releasesBetween } from '../changelog';
import {
  DEFAULT_KEYS,
  TERMINAL_ACTIONS,
  comboFromEvent,
  formatCombo,
  hasCommandModifier,
  terminalKeys,
  type TerminalAction,
} from '../terminalKeys';

const { t, locale } = useI18n();
const dataDir = ref(store.settings!.data_dir);
const saving = ref(false);
const dataDirDirty = computed(() => dataDir.value.trim() !== store.settings?.data_dir);
const route = useRoute();

const isWindows = computed(() => store.info?.platform.startsWith('windows') ?? false);
const binDir = computed(() => store.info?.bin_dir ?? '');
/** Snippets quote the folder for their shell, so paths with spaces or quotes stay intact. */
const pathSnippets = computed(() => {
  const dir = binDir.value;
  if (isWindows.value) {
    const ps = dir.replace(/'/g, "''");
    return [
      {
        label: t('settings.pathWindows'),
        code: `[Environment]::SetEnvironmentVariable('Path', '${ps};' + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')`,
      },
    ];
  }
  const sh = dir.replace(/(["\\$`])/g, '\\$1');
  const fish = dir.replace(/(['\\])/g, '\\$1');
  return [
    { label: t('settings.pathUnix'), code: `export PATH="${sh}:$PATH"` },
    { label: t('settings.pathFish'), code: `fish_add_path '${fish}'` },
  ];
});

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast(t('services.copied'));
  } catch (e) {
    toastError(e);
  }
}

const languages: { value: Settings['language']; label: string }[] = [
  { value: 'id', label: 'Bahasa Indonesia' },
  { value: 'en', label: 'English' },
];
const themes: { value: Settings['theme']; icon: IconName }[] = [
  { value: 'system', icon: 'monitor' },
  { value: 'light', icon: 'sun' },
  { value: 'dark', icon: 'moon' },
];
const accents: Settings['accent'][] = ['cheese', 'blue', 'teal', 'violet'];

const editors = ref<Editor[]>([]);
/** A saved editor that is no longer installed shows as automatic, which is what opens. */
const editorChoice = computed(() => {
  const id = store.settings?.editor ?? '';
  return editors.value.some((e) => e.id === id) ? id : '';
});

/** Language, theme and toggles apply immediately. */
async function patch(update: Partial<Settings>) {
  await attempt(async () => applySettings(await api.updateSettings(update)));
}

/** On failure the switch snaps back to the saved value. */
async function toggleLaunchAtLogin(input: HTMLInputElement) {
  await patch({ launch_at_login: input.checked });
  input.checked = store.settings?.launch_at_login ?? false;
}

/** Shortcut being recorded: the next key combination pressed on its button. */
const recording = ref<TerminalAction | null>(null);
const customKeys = computed(() => store.settings?.terminal_keys ?? {});

/** `null` restores the default; `''` turns the shortcut off. */
async function saveKey(action: TerminalAction, combo: string | null) {
  const next = { ...customKeys.value };
  if (combo === null || combo === DEFAULT_KEYS[action]) delete next[action];
  else next[action] = combo;
  await patch({ terminal_keys: next });
}

function recordKey(action: TerminalAction, e: KeyboardEvent) {
  if (recording.value !== action || e.key === 'Tab') return;
  e.preventDefault();
  e.stopPropagation();
  const plain = !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey;
  if (plain && e.key === 'Escape') {
    recording.value = null;
    return;
  }
  if (plain && (e.key === 'Backspace' || e.key === 'Delete')) {
    recording.value = null;
    saveKey(action, '');
    return;
  }
  const combo = comboFromEvent(e);
  if (!combo) return; // a modifier on its own: keep listening
  if (!hasCommandModifier(combo)) {
    toast(t('settings.keysNeedModifier'), 'error');
    return;
  }
  const taken = TERMINAL_ACTIONS.find((a) => a !== action && terminalKeys.value[a] === combo);
  if (taken) {
    toast(t('settings.keysTaken', { action: t(`settings.keyActions.${taken}`) }), 'error');
    return;
  }
  recording.value = null;
  saveKey(action, combo);
}

const keyText = (combo: string) => (combo ? formatCombo(combo) : t('settings.keysNone'));

const historyDialog = ref<InstanceType<typeof ChangelogDialog> | null>(null);

/** Every version between this build and the update, from the updater notes. */
const updateNotes = computed(() => {
  const u = store.update;
  return u ? localizedNotes(u.notes, u.notes_i18n, locale.value) : null;
});
const updateReleases = computed(() => {
  const u = store.update;
  return u ? releasesBetween(parseChangelog(updateNotes.value), u.current_version, u.version) : [];
});
const historyReleases = computed(() => history(locale.value));

const checking = ref(false);
const installing = ref(false);
const progress = ref('');
const progressPct = ref<number | null>(null);
let unlisten: UnlistenFn | undefined;

async function checkUpdate() {
  checking.value = true;
  try {
    store.update = await api.checkUpdate();
    if (!store.update) toast(t('update.upToDate'));
  } catch (e) {
    toastError(e);
  } finally {
    checking.value = false;
  }
}

async function installUpdate() {
  installing.value = true;
  progress.value = '';
  progressPct.value = null;
  try {
    await api.installUpdate(); // the app relaunches on success
  } catch (e) {
    toastError(e);
    store.update = null;
    installing.value = false;
  }
}

const globalPath = ref<GlobalPath | null>(null);
const pathBusy = ref(false);

async function togglePath(on: boolean) {
  pathBusy.value = true;
  try {
    globalPath.value = on ? await api.addToPath() : await api.removeFromPath();
    toast(on ? t('settings.pathAdded') : t('settings.pathRemoved'));
  } catch (e) {
    toastError(e);
  } finally {
    pathBusy.value = false;
  }
}

onMounted(async () => {
  api.listEditors().then((list) => (editors.value = list), toastError);
  api.globalPathStatus().then((s) => (globalPath.value = s), toastError);
  if (route.hash) {
    await nextTick();
    document.getElementById(route.hash.slice(1))?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }
  unlisten = await events.updateProgress((p) => {
    const mb = (n: number) => (n / 1048576).toFixed(1);
    progress.value = p.total ? `${mb(p.downloaded)} / ${mb(p.total)} MB` : `${mb(p.downloaded)} MB`;
    progressPct.value = p.total ? Math.min(100, (p.downloaded / p.total) * 100) : null;
  });
});
onUnmounted(() => unlisten?.());

async function saveDataDir() {
  saving.value = true;
  const ok = await attempt(async () => {
    applySettings(await api.updateSettings({ data_dir: dataDir.value.trim() }));
    store.info = await api.appInfo();
  });
  saving.value = false;
  if (ok) toast(t('settings.saved'));
}
</script>

<template>
  <div class="page narrow">
    <header class="page-head">
      <div>
        <h1>{{ t('settings.title') }}</h1>
        <p>{{ t('settings.subtitle') }}</p>
      </div>
    </header>

    <section class="card group">
      <div class="group-head">
        <span class="tile"><AppIcon name="globe" /></span>
        <div>
          <h2>{{ t('settings.general') }}</h2>
          <p class="hint">{{ t('settings.generalHint') }}</p>
        </div>
      </div>

      <div class="set-row">
        <div class="set-text">
          <strong id="lang-label">{{ t('settings.language') }}</strong>
        </div>
        <div class="seg" role="radiogroup" aria-labelledby="lang-label">
          <label v-for="l in languages" :key="l.value" class="seg-item" :class="{ active: store.settings?.language === l.value }">
            <input
              class="sr-only"
              type="radio"
              name="language"
              :value="l.value"
              :checked="store.settings?.language === l.value"
              @change="patch({ language: l.value })"
            />
            {{ l.label }}
          </label>
        </div>
      </div>

      <div class="set-row">
        <div class="set-text">
          <strong id="theme-label">{{ t('settings.theme') }}</strong>
        </div>
        <div class="seg" role="radiogroup" aria-labelledby="theme-label">
          <label v-for="th in themes" :key="th.value" class="seg-item" :class="{ active: store.settings?.theme === th.value }">
            <input
              class="sr-only"
              type="radio"
              name="theme"
              :value="th.value"
              :checked="store.settings?.theme === th.value"
              @change="patch({ theme: th.value })"
            />
            <AppIcon :name="th.icon" :size="17" />{{ t(`settings.themes.${th.value}`) }}
          </label>
        </div>
      </div>

      <div class="set-row">
        <div class="set-text">
          <strong id="accent-label">{{ t('settings.accent') }}</strong>
        </div>
        <div class="swatches" role="radiogroup" aria-labelledby="accent-label">
          <label
            v-for="a in accents"
            :key="a"
            class="swatch"
            :class="{ active: store.settings?.accent === a }"
            :data-accent="a"
            :title="t(`settings.accents.${a}`)"
          >
            <input
              class="sr-only"
              type="radio"
              name="accent"
              :value="a"
              :checked="store.settings?.accent === a"
              @change="patch({ accent: a })"
            />
            <span class="sr-only">{{ t(`settings.accents.${a}`) }}</span>
            <AppIcon v-if="store.settings?.accent === a" name="check" :size="16" />
          </label>
        </div>
      </div>

      <div class="set-row">
        <div class="set-text">
          <label for="editor-select"><strong>{{ t('settings.editor') }}</strong></label>
          <span class="hint">{{ t('settings.editorHint') }}</span>
        </div>
        <select
          id="editor-select"
          class="select"
          :value="editorChoice"
          :disabled="!editors.length"
          @change="patch({ editor: ($event.target as HTMLSelectElement).value })"
        >
          <option v-if="!editors.length" value="">{{ t('settings.editorNone') }}</option>
          <template v-else>
            <option value="">{{ t('settings.editorAuto', { name: editors[0].name }) }}</option>
            <option v-for="e in editors" :key="e.id" :value="e.id">{{ e.name }}</option>
          </template>
        </select>
      </div>
    </section>

    <section class="card group">
      <div class="group-head">
        <span class="tile"><AppIcon name="server" /></span>
        <div>
          <h2>{{ t('settings.servicesTitle') }}</h2>
          <p class="hint">{{ t('settings.servicesHint') }}</p>
        </div>
      </div>
      <label class="set-row clickable">
        <div class="set-text">
          <strong>{{ t('settings.autoRestartTitle') }}</strong>
          <span class="hint">{{ t('settings.autoRestart') }}</span>
        </div>
        <input
          class="switch"
          type="checkbox"
          :checked="store.settings?.auto_restart"
          @change="patch({ auto_restart: ($event.target as HTMLInputElement).checked })"
        />
      </label>
      <label class="set-row clickable">
        <div class="set-text">
          <strong>{{ t('settings.launchAtLoginTitle') }}</strong>
          <span class="hint">{{ t('settings.launchAtLogin') }}</span>
        </div>
        <input
          class="switch"
          type="checkbox"
          :checked="store.settings?.launch_at_login"
          @change="toggleLaunchAtLogin($event.target as HTMLInputElement)"
        />
      </label>
    </section>

    <form class="card group" @submit.prevent="saveDataDir">
      <div class="group-head">
        <span class="tile"><AppIcon name="drive" /></span>
        <div>
          <h2>{{ t('settings.storage') }}</h2>
          <p class="hint">{{ t('settings.dataDirHint') }}</p>
        </div>
      </div>
      <label class="field">
        <span class="label">{{ t('settings.dataDir') }}</span>
        <div class="row nowrap">
          <input v-model="dataDir" class="input mono grow" required spellcheck="false" />
          <button class="btn icon-only" type="button" :title="t('common.folder')" :aria-label="t('common.folder')" @click="attempt(() => api.openFolder('root'))">
            <AppIcon name="folder" />
          </button>
        </div>
      </label>
      <div class="row end">
        <button v-if="dataDirDirty" class="btn" type="button" @click="dataDir = store.settings!.data_dir">{{ t('common.cancel') }}</button>
        <button class="btn primary" type="submit" :disabled="saving || !dataDirDirty"><AppIcon name="check" />{{ t('common.save') }}</button>
      </div>
    </form>

    <section class="card group">
      <div class="group-head">
        <span class="tile"><AppIcon name="download" /></span>
        <div>
          <h2>{{ t('update.title') }}</h2>
          <p class="hint">{{ t('settings.version', { v: store.info?.version ?? '', p: store.info?.platform ?? '' }) }}</p>
        </div>
        <span class="spacer" />
        <button class="btn" :disabled="checking || installing" @click="checkUpdate">
          <AppIcon name="restart" :class="{ spin: checking }" />{{ checking ? t('update.checking') : t('update.check') }}
        </button>
      </div>

      <Transition name="fade">
        <div v-if="store.update" class="update-box">
          <div class="row">
            <span class="badge info">{{ t('update.newVersion', { v: store.update.version }) }}</span>
          </div>
          <template v-if="updateReleases.length">
            <strong>{{ t('changelog.inUpdate') }}</strong>
            <div class="update-notes">
              <ChangelogList :releases="updateReleases" />
            </div>
          </template>
          <p v-else-if="updateNotes" class="notes">{{ updateNotes }}</p>
          <p class="hint">{{ t('update.note') }}</p>
          <div v-if="installing" class="prog" role="status">
            <div class="bar" :class="{ indeterminate: progressPct === null }">
              <span :style="{ width: `${progressPct ?? 0}%` }" />
            </div>
            <span class="hint mono">{{ t('update.installing', { p: progress }) }}</span>
          </div>
          <div class="row">
            <button class="btn primary lg" :disabled="installing" @click="installUpdate">
              <AppIcon :name="installing ? 'restart' : 'download'" :class="{ spin: installing }" />{{ t('update.install') }}
            </button>
          </div>
        </div>
      </Transition>

      <label class="set-row clickable">
        <div class="set-text">
          <strong>{{ t('update.autoTitle') }}</strong>
          <span class="hint">{{ t('update.auto') }}</span>
        </div>
        <input
          class="switch"
          type="checkbox"
          :checked="store.settings?.check_updates"
          @change="patch({ check_updates: ($event.target as HTMLInputElement).checked })"
        />
      </label>
    </section>

    <section id="terminal" class="card group">
      <div class="group-head">
        <span class="tile"><AppIcon name="terminal" /></span>
        <div>
          <h2>{{ t('settings.terminal') }}</h2>
          <p class="hint">{{ t('settings.terminalHint') }}</p>
        </div>
      </div>
      <div class="field">
        <span class="label">{{ t('settings.binDir') }}</span>
        <div class="code-row">
          <code>{{ binDir }}</code>
          <button class="btn sm ghost icon-only" :title="t('services.copy')" :aria-label="t('services.copy')" @click="copy(binDir)">
            <AppIcon name="copy" :size="16" />
          </button>
        </div>
      </div>
      <div v-if="globalPath" class="field path-auto">
        <span v-if="globalPath.on_path" class="badge ok"><AppIcon name="check" :size="14" />{{ t('settings.pathOn') }}</span>
        <span v-else class="badge warn">{{ t('settings.pathOff') }}</span>
        <button v-if="globalPath.on_path" class="btn sm ghost" :disabled="pathBusy" @click="togglePath(false)">
          {{ t('settings.pathRemove') }}
        </button>
        <button v-else class="btn sm primary" :disabled="pathBusy" @click="togglePath(true)">
          <AppIcon :name="pathBusy ? 'restart' : 'terminal'" :size="16" :class="{ spin: pathBusy }" />{{ t('settings.pathAuto') }}
        </button>
      </div>
      <p v-if="globalPath && !globalPath.on_path" class="hint">{{ t('settings.pathManual') }}</p>
      <div v-for="s in pathSnippets" v-show="!globalPath?.on_path" :key="s.code" class="field">
        <span class="hint">{{ s.label }}</span>
        <div class="code-row">
          <code>{{ s.code }}</code>
          <button class="btn sm ghost icon-only" :title="t('services.copy')" :aria-label="t('services.copy')" @click="copy(s.code)">
            <AppIcon name="copy" :size="16" />
          </button>
        </div>
      </div>
    </section>

    <section id="terminal-keys" class="card group">
      <div class="group-head">
        <span class="tile"><AppIcon name="zap" /></span>
        <div>
          <h2>{{ t('settings.keys') }}</h2>
          <p class="hint">{{ t('settings.keysHint') }}</p>
        </div>
        <span class="spacer" />
        <button v-if="Object.keys(customKeys).length" class="btn sm" @click="patch({ terminal_keys: {} })">
          <AppIcon name="restart" :size="16" />{{ t('settings.keysResetAll') }}
        </button>
      </div>
      <div v-for="a in TERMINAL_ACTIONS" :key="a" class="set-row">
        <div class="set-text">
          <strong>{{ t(`settings.keyActions.${a}`) }}</strong>
        </div>
        <div class="row nowrap">
          <button
            v-if="a in customKeys"
            class="btn sm ghost icon-only"
            :title="t('settings.keysReset', { key: formatCombo(DEFAULT_KEYS[a]) })"
            :aria-label="t('settings.keysReset', { key: formatCombo(DEFAULT_KEYS[a]) })"
            @click="saveKey(a, null)"
          >
            <AppIcon name="restart" :size="16" />
          </button>
          <button
            class="key-btn"
            :class="{ recording: recording === a, off: !terminalKeys[a] }"
            :aria-label="`${t(`settings.keyActions.${a}`)}: ${recording === a ? t('settings.keysPress') : keyText(terminalKeys[a])}`"
            @click="recording = recording === a ? null : a"
            @keydown="recordKey(a, $event)"
            @keyup="recording === a && $event.preventDefault()"
            @blur="recording === a && (recording = null)"
          >
            <span v-if="recording === a">{{ t('settings.keysPress') }}</span>
            <kbd v-else class="mono">{{ keyText(terminalKeys[a]) }}</kbd>
          </button>
        </div>
      </div>
      <p class="hint">{{ t('settings.keysTip') }}</p>
    </section>

    <section v-if="store.info" class="card about">
      <img :src="logoUrl" alt="" width="56" height="56" />
      <div>
        <h2>CheesEnv</h2>
        <p class="hint">{{ t('settings.version', { v: store.info.version, p: store.info.platform }) }} · MIT</p>
        <p class="hint">{{ t('settings.aboutText') }}</p>
      </div>
      <span class="spacer" />
      <button v-if="historyReleases.length" class="btn" @click="historyDialog?.open()">
        <AppIcon name="logs" />{{ t('changelog.history') }}
      </button>
    </section>

    <ChangelogDialog ref="historyDialog" :title="t('changelog.history')" :releases="historyReleases" />
  </div>
</template>

<style scoped>
.key-btn {
  min-width: 168px;
  height: 38px;
  padding: 0 14px;
  border: 1px solid var(--line-strong);
  border-radius: 10px;
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: 13.5px;
  font-weight: 600;
  cursor: pointer;
}

.key-btn:hover {
  border-color: var(--ink-3);
}

.key-btn kbd {
  font-size: 13px;
}

.key-btn.off {
  color: var(--ink-3);
}

.key-btn.recording {
  border-color: var(--primary);
  background: var(--primary-soft);
  color: var(--primary-text);
  box-shadow: 0 0 0 3px var(--ring);
}

.narrow {
  max-width: 860px;
}

.group {
  display: grid;
  gap: 18px;
  padding: 22px 24px;
}

.group-head {
  display: flex;
  align-items: center;
  gap: 14px;
}

.group-head p {
  margin-top: 2px;
}

.set-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 14px 20px;
  padding-top: 18px;
  border-top: 1px solid var(--line);
}

.set-row.clickable {
  cursor: pointer;
}

.set-text {
  display: grid;
  flex: 1 1 220px;
  gap: 2px;
}

.seg {
  display: inline-flex;
  gap: 4px;
  padding: 4px;
  border-radius: 12px;
  background: var(--surface-2);
}

.seg-item {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 38px;
  padding: 0 16px;
  border-radius: 9px;
  color: var(--ink-2);
  font-weight: 600;
  cursor: pointer;
  transition:
    background-color var(--dur) var(--ease),
    color var(--dur) var(--ease),
    box-shadow var(--dur) var(--ease);
}

.seg-item:hover {
  color: var(--ink);
}

.seg-item.active {
  background: var(--surface);
  color: var(--primary-text);
  box-shadow: var(--shadow-md);
}

.seg-item:focus-within {
  box-shadow: 0 0 0 3px var(--ring);
}

.swatches {
  display: inline-flex;
  gap: 10px;
}

/* Each swatch shows its own accent: data-accent re-scopes the --accent palette. */
.swatch {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  background: var(--accent);
  color: var(--accent-on);
  cursor: pointer;
  box-shadow:
    0 0 0 2px var(--surface),
    0 0 0 3px var(--line-strong);
  transition: box-shadow var(--dur) var(--ease), transform var(--dur) var(--ease);
}

.swatch:hover {
  transform: scale(1.08);
}

.swatch.active {
  box-shadow:
    0 0 0 2px var(--surface),
    0 0 0 4px var(--accent);
}

.swatch:focus-within {
  box-shadow:
    0 0 0 2px var(--surface),
    0 0 0 5px var(--ring);
}

.nowrap {
  flex-wrap: nowrap;
}

.grow {
  flex: 1;
}

.end {
  justify-content: flex-end;
}

.path-auto {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
}

.code-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 6px 6px 14px;
  border-radius: var(--radius-sm);
  background: var(--code-bg);
  color: var(--code-ink);
}

.code-row code {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.code-row .btn {
  --btn-ink: var(--code-ink);
  --btn-bg-hover: rgb(255 255 255 / 0.08);
}

.update-box {
  display: grid;
  gap: 12px;
  padding: 16px;
  border-radius: var(--radius);
  background: var(--primary-soft);
}

.notes {
  white-space: pre-wrap;
}

.update-notes {
  max-height: 320px;
  overflow-y: auto;
  padding: 14px 16px;
  border-radius: var(--radius-sm);
  background: var(--surface);
}

.prog {
  display: grid;
  gap: 6px;
}

.about {
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 22px 24px;
}

.about img {
  width: 56px;
  height: 56px;
  flex: none;
}

.about > div {
  display: grid;
  gap: 2px;
}
</style>
