# door-middleware landing notes (t-v2-door-middleware)

Not part of the landing: remove this file before the gate.

## Deploy order (focus, 25 Nov 2026)

This kernel deploy waits until **both** of these are re-admitted with signing middleware and confirmed running on
a production node:

- Axia, which axia-native re-admits.
- The Arni Ops copy, which arniops-v2-port re-admits (v2native/MIDDLEWARE.md at f01d06d).

The reason: read from IR 18, a keyed destination has no middleware and no keys. An old module that asks for a key is
refused `KeyWithoutMiddleware` with nothing sent. Routes are unchanged in this landing.

## Inventory, by node

- **a production node**
  - Axia (3 apps, 6 bundles, 12 header keys): re-admit before the deploy.
  - The Arni Ops copy (15 keys on destinations, 5 routes): its routes keep working. Its destinations need a re-admit
    before the deploy.
  - Steerflow and 3 others: nothing keyed, unaffected.
- **d7nw1d** (prod-check): nothing keyed, unaffected.
- **staging**:
  - Keyed test bundles refuse their keyed calls. Focus accepts that, so there are no re-admits.
  - The 3 hook bundles keep their routes.

## Scope of this landing (signing only)

- **In:** Bytes, byte-native DoorRequest and DoorReply, the SigningModule form, Destination `{ middleware, params, keys }`,
  and egress signing at send time: fresh instance, source-hash grant, pinned host, scrub.
- **Second landing:** routes with a verifying module, deleting VerifierKind, and the event_id containment check.
