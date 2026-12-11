# Temporary public demo

The public showcase is a separate Docker Compose project with its own PostgreSQL volume. It contains only generated fictional identities and must never be connected to the local release database or real personnel records. Visitors can switch development identities and modify its data. It is not a production deployment.

`docker-compose.public-demo.yml` uses a temporary Cloudflare Quick Tunnel. Its HTTPS address changes when the tunnel is recreated, and the app's `PUBLIC_DEMO_ORIGIN` must match that address. The address and a randomly generated database password are stored in the ignored `.env.public-demo` file. Browser push is disabled in this isolated showcase.

The explicit `DEV_AUTH_ALLOW_PUBLIC_DEMO=true` setting is limited to development mode and HTTPS `trycloudflare.com` hostnames. It does not implement user authentication. The ordinary release and production startup guards remain unchanged. Use a real authentication provider and a reviewed deployment for real users or data.

The database is populated separately using `apps/api/fixtures/fwa_nyff_load.sql`, `apps/api/fixtures/fwa_volunteer_load.sql`, `apps/api/fixtures/demo_rank_permissions.sql`, and `apps/api/fixtures/showcase.sql` after startup. Its persistent Docker volume and the local release volume are separate. Stopping the project with `docker compose --env-file .env.public-demo -f docker-compose.public-demo.yml down` retains the demo volume. Do not add `--volumes` if you want to keep its data.
