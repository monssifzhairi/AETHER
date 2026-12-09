/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  // The custom server (server.js) proxies /ws to the Rust core; no rewrites needed.
};

export default nextConfig;
