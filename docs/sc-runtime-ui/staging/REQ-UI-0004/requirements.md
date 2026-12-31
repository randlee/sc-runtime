# Requirement: Nuxt UI, Tailwind and router load only with the AI panel

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0004: Nuxt UI, Tailwind and router load only with the AI panel

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

- `@synaptic-canvas/runtime-ui` MUST NOT load Nuxt UI except through the `./ai` entry point.
- `@synaptic-canvas/runtime-ui` MUST NOT load Tailwind except through the `./ai` entry point.
- `@synaptic-canvas/runtime-ui` MUST NOT load the router except through the `./ai` entry point.
- `@synaptic-canvas/runtime-ui` MUST NOT load the AI panel CSS except through the `./ai` entry point.

### Rationale

D1: Nuxt UI, Tailwind and the router are loaded only by the AI panel entry point and only in apps generated with ai (ANC-016); Tailwind preflight is off and the panel CSS loads only with the panel.

### Success Criteria

**Acceptance Criteria:**

- [ ] A bundle analysis of the main entry finds no Nuxt UI, Tailwind, router or panel CSS module.
