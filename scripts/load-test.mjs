// Exercise real HTTP with fictional sessions in the disposable load stack.
// The test is read-only and checks both response shape and session identity.
import { performance } from 'node:perf_hooks';
import http from 'node:http';

const base = process.env.LOAD_API_URL || 'http://api:3000';
const host = process.env.LOAD_HOST || 'localhost:18080';
const seconds = Number(process.env.LOAD_SECONDS || 60);
const concurrency = Number(process.env.LOAD_CONCURRENCY || 50);
const users = 1000;
if (!Number.isInteger(seconds) || seconds < 1 || !Number.isInteger(concurrency) || concurrency < 1 || concurrency > 1000) throw new Error('Invalid duration or concurrency');

const routes = ['/api/v1/auth/me', '/api/v1/dashboard', '/api/v1/organization/tree', '/api/v1/schedules'];
const latencies = new Map(routes.map((route) => [route, []]));
const failures = [];
let failed = 0;
const identities = new Set();
let next = 0;
let completed = 0;
const started = performance.now();
const deadline = started + seconds * 1000;
const agent = new http.Agent({ keepAlive: true, maxSockets: concurrency });

function request(route, person) {
  return new Promise((resolve, reject) => {
    const url = new URL(base + route);
    const req = http.get(url, { agent, headers: { host, cookie: `purrsonnel_session=soak-${person}` } }, (response) => {
      let body = '';
      response.setEncoding('utf8');
      response.on('data', (chunk) => { body += chunk; });
      response.on('end', () => {
        try { resolve({ status: response.statusCode, data: JSON.parse(body) }); }
        catch (error) { reject(error); }
      });
      response.on('error', reject);
    });
    req.setTimeout(20000, () => req.destroy(new Error('Request timed out')));
    req.on('error', reject);
  });
}

async function worker() {
  while (performance.now() < deadline || next < users) {
    const sequence = next++;
    const person = (sequence % users) + 1;
    // Every user first hits /auth/me; later requests rotate other workflows.
    const route = sequence < users ? routes[0] : routes[1 + (sequence % (routes.length - 1))];
    const requestStart = performance.now();
    try {
      const { status, data } = await request(route, person);
      if (status !== 200) throw new Error(`HTTP ${status}`);
      if (route === routes[0]) {
        if (data.user?.display_name !== `Soak Person ${person}`) throw new Error('Session identity mismatch');
        identities.add(person);
      } else if (route === routes[2] && !Array.isArray(data.departments)) throw new Error('Malformed organization response');
      else if (route === routes[3] && !Array.isArray(data)) throw new Error('Malformed schedules response');
    } catch (error) {
      failed++;
      if (failures.length < 20) failures.push(`${route}: ${error.message}`);
    } finally {
      latencies.get(route).push(performance.now() - requestStart);
      completed++;
    }
  }
}

await Promise.all(Array.from({ length: concurrency }, worker));
agent.destroy();
const elapsed = (performance.now() - started) / 1000;
console.log(`Duration ${elapsed.toFixed(1)}s; concurrency ${concurrency}; ${completed} requests; ${identities.size}/${users} verified identities; ${(completed / elapsed).toFixed(1)} requests/s`);
for (const [route, values] of latencies) {
  values.sort((a, b) => a - b);
  const percentile = (p) => values.length ? values[Math.ceil(values.length * p) - 1].toFixed(0) : 'n/a';
  console.log(`${route}: ${values.length} requests, p50 ${percentile(0.5)}ms, p95 ${percentile(0.95)}ms, p99 ${percentile(0.99)}ms`);
}
if (failed || identities.size !== users) {
  console.error(`FAILED: ${failed} failures; ${identities.size}/${users} identities verified`, failures);
  process.exitCode = 1;
}
