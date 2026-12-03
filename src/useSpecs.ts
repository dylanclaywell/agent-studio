// Loads a session's spec files for the Plan panel, and reloads them when `reloadKey`
// changes (a spec was written, or the session's status changed).

import { onMounted, ref, watch } from "vue";
import { api, errorMessage } from "./api";
import type { SpecFile } from "./types";

export function useSpecs(sessionId: () => string, reloadKey: () => unknown) {
  const specs = ref<SpecFile[]>([]);
  const selected = ref<string | null>(null);
  const text = ref<string | null>(null);
  const error = ref<string | null>(null);
  // The user picked a spec; keep showing it rather than jumping to the newest.
  let picked = false;
  // Only the latest reload may update the state; slower earlier ones are dropped.
  let latest = 0;

  async function reload() {
    const run = ++latest;
    try {
      const list = await api.listSpecs(sessionId());
      if (run !== latest) return;
      specs.value = list;
      if (!picked || !list.some((s) => s.name === selected.value)) {
        picked = false;
        selected.value = list[0]?.name ?? null;
      }
      const body = selected.value ? await api.readSpec(sessionId(), selected.value) : null;
      if (run !== latest) return;
      text.value = body;
      error.value = null;
    } catch (e) {
      if (run === latest) error.value = errorMessage(e);
    }
  }

  function select(name: string) {
    picked = true;
    selected.value = name;
    reload();
  }

  onMounted(reload);
  watch(reloadKey, reload);
  return { specs, selected, text, error, reload, select };
}
