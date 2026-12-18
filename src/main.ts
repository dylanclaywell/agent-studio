import { createApp } from "vue";
import App from "./App.vue";
import "./style.css";
import { startSettings } from "./settings";

import { preloadMonaco } from "./monacoLoader";

startSettings();
createApp(App).mount("#app");
// The diff views' editor, so no review waits the ~1.4 s of its first load.
preloadMonaco();
