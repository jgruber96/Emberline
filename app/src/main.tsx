import React from "react";
import ReactDOM from "react-dom/client";
// The fonts are bundled with the app; nothing is fetched at run time.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "./styles/theme.css";
import "./styles/app.css";
import "./styles/ui.css";
import "./styles/screens.css";
import App from "./App";
import { refuseDrops, stayOnTheApp } from "./lib/stay";
import { applyMode, applyTheme, storedMode, storedTheme } from "./lib/theme";

// Before anything else can run: from here on the page cannot be taken
// anywhere but the app.
stayOnTheApp();
refuseDrops();

// Before the first paint, so the window never flashes the wrong look. The
// mode first: before there were themes it was kept under the theme's key,
// which applying the theme then takes over.
applyMode(storedMode());
applyTheme(storedTheme());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
