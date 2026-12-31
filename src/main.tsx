import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { OrbApp } from "./features/orb/OrbApp";
import "./styles/global.css";
import "./styles/orb.css";

const orbDocument = new URLSearchParams(window.location.search).get("orb") === "1";
document.documentElement.classList.toggle("orb-document", orbDocument);
document.body.classList.toggle("orb-document", orbDocument);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {orbDocument ? <OrbApp /> : <App />}
  </StrictMode>,
);

