import { App } from "@modelcontextprotocol/ext-apps";
import { createWidget } from "./actions.js";
const app = new App({ name: "j-0b-widget-view", version: "0.1.0" }, {});
const state = document.querySelector("#state");
const output = document.querySelector("#result");
function display(result) {
  output.textContent = JSON.stringify(result, null, 2);
  state.textContent = result.structuredContent ? "structuredContent received" : "No structuredContent";
}
app.ontoolresult = display;
document.querySelector("#create").addEventListener("submit", async event => {
  event.preventDefault();
  try { display(await createWidget(app, document.querySelector("#name").value)); }
  catch (error) { state.textContent = String(error); }
});
try { await app.connect(); state.textContent = "Connected; create a widget"; }
catch (error) { state.textContent = String(error); }
