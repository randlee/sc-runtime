import selectorParser from "postcss-selector-parser";

const scopeClass = "sc-ai-panel";

export function scopePanelCss() {
  return {
    postcssPlugin: "sc-runtime-ui-ai-panel-scope",
    Once(root) {
      const initialValues = new Map();
      root.walkAtRules("property", (rule) => {
        const name = rule.params.trim();
        let initialValue;
        rule.walkDecls("initial-value", (declaration) => {
          initialValue = declaration.value;
        });
        if (name.startsWith("--tw-") && initialValue !== undefined) {
          initialValues.set(name, initialValue);
        }
        rule.remove();
      });
      if (initialValues.size > 0) {
        root.prepend({
          type: "rule",
          selector: ":root",
          nodes: [],
        });
        const defaults = root.nodes[0];
        for (const [name, value] of initialValues) {
          defaults.append({ type: "decl", prop: name, value });
        }
      }
      root.walkRules((rule) => {
        if (isKeyframe(rule)) return;
        rule.selector = selectorParser((selectors) => {
          selectors.each((selector) => {
            const rootPseudo = selector.nodes.find(
              (node) =>
                node.type === "pseudo" &&
                (node.value === ":root" || node.value === ":host"),
            );
            if (rootPseudo) {
              rootPseudo.replaceWith(
                selectorParser.className({ value: scopeClass }),
              );
              return;
            }
            selector.prepend(selectorParser.combinator({ value: " " }));
            selector.prepend(selectorParser.className({ value: scopeClass }));
          });
        }).processSync(rule.selector);
      });
    },
  };
}

function isKeyframe(rule) {
  for (let parent = rule.parent; parent; parent = parent.parent) {
    if (parent.type === "atrule" && parent.name.endsWith("keyframes")) {
      return true;
    }
  }
  return false;
}

scopePanelCss.postcss = true;
