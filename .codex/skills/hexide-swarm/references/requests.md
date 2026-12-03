# Requests to a lower module

A dev agent that finds a lower module's API missing requests a task. It does not edit the lower module and does not work around the gap. (Owner, 29 Nov 2026.)

The wave's architect reviews each request against the Hexide rules and rules on it immediately, not at the next wave: a request is a change to a lower module's public API, which is what those rules decide, and waiting a wave would stall the requester over what is usually one function.

| Step | Who | What |
|---|---|---|
| 1 | Dev agent in module B | Files a request bead in module A's feature: the item it needs as a signature, why, and which of its tasks is blocked; and a follow-up bead in module B, same assignee, with an edge to the request |
| 2 | Architect | Refuses a request aimed at a module that is not in a lower layer of the layer record |
| 3 | Dev agent in module B | Finishes and commits what does not depend on the request; closes its bead as partial |
| 4 | Architect | Approves (the request becomes a dev bead in module A and runs when A is free), answers ("use the existing X"; the request closes and the follow-up becomes ready), or refuses with the reason |
| 5 | `bd ready` | Orders the rest: A's bead, then B's follow-up |

A request the architect cannot decide inside the Hexide rules becomes a decision bead (`decisions.md`). The follow-up stays blocked; everything else continues.

**Status:** steps 1 and 2 are a proposal. A helper that does step 1 in one call and makes step 2 mechanical is listed in `scripts-needed.md` and not written.
