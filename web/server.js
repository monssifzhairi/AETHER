// AETHER custom Next.js server:
//  - serves the Next app (dev or production)
//  - proxies WebSocket upgrades on /ws to the Rust simulation core by
//    piping the raw TCP connection (the core performs the WS handshake).
//
// Browser → https://<preview-host>/ws → this server → 127.0.0.1:9100 (core)
const { createServer } = require("http");
const net = require("net");
const next = require("next");

const dev = process.env.NODE_ENV !== "production";
const app = next({ dev });
const handle = app.getRequestHandler();

const CORE_HOST = process.env.CORE_HOST || "127.0.0.1";
const CORE_PORT = Number(process.env.CORE_PORT || 9100);
const PORT = Number(process.env.PORT || 3000);

const server = createServer((req, res) => {
  handle(req, res);
});

server.on("upgrade", (req, socket, head) => {
  const url = req.url || "";
  if (!url.startsWith("/ws")) {
    socket.destroy();
    return;
  }
  const upstream = net.connect(CORE_PORT, CORE_HOST, () => {
    const lines = [`${req.method} ${url} HTTP/1.1`];
    for (let i = 0; i < req.rawHeaders.length; i += 2) {
      lines.push(`${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}`);
    }
    upstream.write(lines.join("\r\n") + "\r\n\r\n");
    if (head && head.length) upstream.write(head);
    upstream.pipe(socket);
    socket.pipe(upstream);
  });
  const kill = () => {
    upstream.destroy();
    socket.destroy();
  };
  upstream.on("error", kill);
  socket.on("error", kill);
  upstream.setTimeout(0);
});

app.prepare().then(() => {
  server.listen(PORT, "0.0.0.0", () => {
    console.log(
      `[aether-web] ready on http://0.0.0.0:${PORT} (${dev ? "dev" : "prod"}) → ws proxy → ${CORE_HOST}:${CORE_PORT}`
    );
  });
});
