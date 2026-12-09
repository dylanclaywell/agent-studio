import { createApp } from "vue";
import App from "./App.vue";
import "./style.css";
import { startSettings } from "./settings";

startSettings();
createApp(App).mount("#app");
