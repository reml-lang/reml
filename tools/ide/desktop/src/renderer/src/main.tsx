import ReactDOM from "react-dom/client";
import { migrateLegacyPersistKeys } from "./stores/persistMigration";
import { App } from "./App";
import "./styles.css";

migrateLegacyPersistKeys();

ReactDOM.createRoot(document.getElementById("root")!).render(<App />);
