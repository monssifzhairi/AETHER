import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "AETHER — Humanoid Artificial Life Simulator",
  description:
    "Live artificial life simulation: autonomous humanoid organisms with needs, perception, memory, learning and evolution.",
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
