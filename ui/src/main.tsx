import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import { App } from "./App";
import { CaptureOverlay } from "./components/CaptureOverlay";

const params = new URLSearchParams(window.location.search);
const isCaptureMode = params.get("mode") === "capture";

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>{isCaptureMode ? <CaptureOverlay /> : <App />}</StrictMode>
  );
}
