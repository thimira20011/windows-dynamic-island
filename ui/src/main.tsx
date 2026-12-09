import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import { App } from "./App";

const CaptureOverlay = lazy(() =>
  import("./components/CaptureOverlay").then((m) => ({ default: m.CaptureOverlay }))
);

const params = new URLSearchParams(window.location.search);
const isCaptureMode = params.get("mode") === "capture";

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      {isCaptureMode ? (
        <Suspense fallback={null}>
          <CaptureOverlay />
        </Suspense>
      ) : (
        <App />
      )}
    </StrictMode>
  );
}
