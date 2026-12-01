# Local load-test observations

These are observations from the isolated Docker load stack on November 30, 2026, using the development API image and disposable PostgreSQL. The fixture contains 1,000 fictional users and sessions. Requests use HTTP with persistent connections on the local Docker network. The workload verifies every session's identity once, then repeatedly reads the dashboard, organization tree, and schedules. It does not exercise writes, external networks, phone notifications, browser rendering, or real authentication.

| Fixture | Workers | Duration | Successful requests | Verified identities | Requests/second | Slowest route p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline identities | 50 | 60.0 s | 107,855 | 1,000 | 1,796.8 | 59 ms |
| Baseline identities | 1,000 | 60.5 s | 99,242 | 1,000 | 1,639.2 | 2,361 ms |
| 500 staff, 500 volunteers | 1,000 | 60.6 s | 105,219 | 1,000 | 1,737.0 | 2,543 ms |

All corrected runs reported zero failed responses. The peak-concurrency runs overlapped with compilation and other testing, so their latencies are contention observations, not isolated benchmarks. The current fixture has 500 staff and 500 volunteers, but does not populate a full event's departments, shifts, or request history. These numbers are not a production capacity guarantee; the workload uses development authentication and local infrastructure. The first attempted run received 403 responses because the client library did not send the expected Host header; it was corrected and is excluded from the table.

Run instructions and configuration are in [TESTING.md](TESTING.md). Increase the duration and test real deployment hardware and a representative read/write mix before making capacity commitments.
