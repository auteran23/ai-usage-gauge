import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  base: "/ai-usage-gauge/", // GitHub Pages 프로젝트 페이지 서브경로
  plugins: [react()],
});
