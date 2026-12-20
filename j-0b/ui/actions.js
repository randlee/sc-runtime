// Shared with the automated bridge probe; this calls the real ext-apps API.
export async function createWidget(app, name) {
  return app.callServerTool({ name: "widget_create", arguments: { name } });
}
