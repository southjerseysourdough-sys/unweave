import "./index.css";
import React from "react";
import ReactDOM from "react-dom/client";
import { loadSettings } from "@/lib/settings";
import { followTheme } from "@/lib/themes";
import App from "./App";

// The webview's own menu offers Reload and Save As, which would lose the list.
if (import.meta.env.PROD) {
  window.addEventListener("contextmenu", (event) => {
    if (!(event.target as HTMLElement).closest("input,[data-selectable]")) event.preventDefault();
  });
}

const root = document.getElementById("root");
if (root) {
  void loadSettings().then(() => {
    followTheme();
    ReactDOM.createRoot(root).render(
      <React.StrictMode>
        <App />
      </React.StrictMode>,
    );
  });
}
