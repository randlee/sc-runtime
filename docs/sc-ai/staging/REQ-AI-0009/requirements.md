# Requirement: Profile requires a backend and embeds the sc-invoke launch fragment

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0009: Profile requires a backend and embeds the sc-invoke launch fragment

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `Profile` MUST require a backend name.
- `Profile` MUST carry its launch settings as an sc-invoke launch fragment.

### Rationale

D7.1 and D8 B-1 keep the backend the one required field with no Default; D8 A-1 and D7.4 reuse sc-invoke's launch fragment so sc-ai has no env types of its own (D6). Every launch setting stays optional (ANC-013, ANC-017).

### Success Criteria

**Acceptance Criteria:**

- [ ] Deserializing a profile without a backend fails.
- [ ] The public API snapshot of sc-ai shows `Profile` holding the sc-invoke launch fragment type and no sc-ai environment type.
