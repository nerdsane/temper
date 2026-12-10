# Red before green: a capped agent's follow-on gives no grant

What `temper-v2 dst a_capped_agents_follow_on_gives_no_grant` printed for seeds 0 to 2 at a801bf37f4, the scenario on
main 78f8ca8c2 before `cause_standing` read `only_roles`, on a warm Tensorlake box, 2 December 2026 (warm job
v2-roles-from-records-20261202T015219Z-88364). All three failed the same way: the agent, capped to `nominator`, kept
may-change-apps on its add, so the control actor decided the give under the uncapped policy, where its person is an
owner, and applied it; the Founder record stood `Holding`, read at position 1 with the phase `Holding` each time.

## A capped caller's follow-on grant decided under the uncapped policy (S-AUTH-08, S-POLICY-09)

```
seed=0 trace=60f8da153b94652b transition 26348: the give of the role founder that the capped agent's add asked, its claim holding only nominator, ended with the Founder record read as 200 {... "phase":"Holding" ...}, where it should be refused and the record stand Turned
seed=1 trace=661d0995ad2158cb transition 16026: (the same)
seed=2 trace=9c4f4f72540ed4a5 transition 16524: (the same)
```

## Green

At ce782c607e, with the fix (`cause_standing` says may-not whenever `only_roles` is set), seeds 0 to 2 passed (warm job
v2-roles-from-records-20261202T015219Z-88377): traces f7bdff89eaee4bbb, 61b4e221a14eb9d4 and 9817fefa26324203.
