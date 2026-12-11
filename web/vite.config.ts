import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// BASE is set by the GitHub Pages workflow (e.g. /gto-lab/)
export default defineConfig({
  base: process.env.BASE ?? '/',
  plugins: [react()],
  worker: { format: 'es' },
})
