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
import { standIn } from "./mock";
import { stayOnTheApp } from "./lib/stay";
import { applyTheme, storedTheme } from "./lib/theme";

// Before anything else can run: from here on the page cannot be taken
// anywhere but the app.
stayOnTheApp();

// The stand-in engine answers at once unless told otherwise. In the app it
// takes about as long as an engine would, so that waiting looks like waiting.
standIn.setLatency(1);

// Before the first paint, so the window never flashes the wrong theme.
applyTheme(storedTheme());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
