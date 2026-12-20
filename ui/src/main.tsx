import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/plus-jakarta-sans";
import "@fontsource-variable/jetbrains-mono";
import "./styles/tokens.css";
import App from "./App";

const ZOOM_KEYS = new Set(["+", "-", "=", "0", "_"]);
const EDITABLE_SELECTOR = "input, textarea, pre, code, [data-selectable='true']";

function installDesktopErgonomics(): void {
  window.addEventListener(
    "wheel",
    (event) => {
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
      }
    },
    { passive: false },
  );

  window.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && ZOOM_KEYS.has(event.key)) {
      event.preventDefault();
    }
  });

  const blockGesture = (event: Event) => {
    event.preventDefault();
  };
  document.addEventListener("gesturestart", blockGesture, { passive: false });
  document.addEventListener("gesturechange", blockGesture, { passive: false });
  document.addEventListener("gestureend", blockGesture, { passive: false });

  document.addEventListener("contextmenu", (event) => {
    const target = event.target;
    if (target instanceof Element && target.closest(EDITABLE_SELECTOR)) {
      return;
    }
    event.preventDefault();
  });
}

installDesktopErgonomics();

const rootEl = document.getElementById("root");
if (!rootEl) {
  throw new Error("Missing #root mount element.");
}

createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
