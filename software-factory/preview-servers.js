import { createServer, request as httpRequest } from "node:http";
import { readFileSync, existsSync, statSync } from "node:fs";
import { readdirSync } from "node:fs";

const SANDBOX_BASE = "/tmp/sf-sandbox";
const PORTS = { A: 4701, B: 4702, C: 4703 };

// Find the latest run directory (by mtime — lexicographic sort breaks when
// run ids don't sort by creation order, e.g. run-...-6184db vs run-...-517144)
const runs = readdirSync(SANDBOX_BASE)
  .filter(d => d.startsWith("run-"))
  .map(d => ({ d, m: statSync(`${SANDBOX_BASE}/${d}`).mtimeMs }))
  .sort((a, b) => b.m - a.m)
  .map(x => x.d);
const runId = runs[0];
if (!runId) { console.log("No runs found"); process.exit(1); }

console.log(`[previews] serving run: ${runId}`);

for (const [letter, port] of Object.entries(PORTS)) {
  const dashPath = `${SANDBOX_BASE}/${runId}/team-${letter}/software-factory/dashboard/index.html`;

  const server = createServer((req, res) => {
    // Proxy API requests to main server
    if (req.url.startsWith("/api/")) {
      const proxyReq = httpRequest(
        { hostname: "127.0.0.1", port: 4600, path: req.url, method: req.method,
          headers: { ...req.headers, host: "localhost:4600" } },
        (proxyRes) => {
          res.writeHead(proxyRes.statusCode || 502, proxyRes.headers);
          proxyRes.pipe(res);
        }
      );
      proxyReq.on("error", () => { res.writeHead(502); res.end("API unavailable"); });
      req.pipe(proxyReq);
      return;
    }
    // Serve dashboard HTML
    if (req.url === "/" || req.url === "/index.html") {
      if (existsSync(dashPath)) {
        res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
        res.end(readFileSync(dashPath));
      } else {
        res.writeHead(404);
        res.end("Dashboard not found for this team");
      }
    } else {
      res.writeHead(404);
      res.end("Not found");
    }
  });

  server.on("error", (err) => {
    if (err.code === "EADDRINUSE") {
      console.log(`[previews] Team ${letter}: port ${port} already in use (existing server still running)`);
    } else {
      console.error(`[previews] Team ${letter}: ${err.message}`);
    }
  });

  server.listen(port, "127.0.0.1");
  console.log(`[previews] Team ${letter}: http://localhost:${port} (${existsSync(dashPath) ? "serving" : "no file"})`);
}
