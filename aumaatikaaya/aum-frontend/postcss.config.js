export default {
  plugins: {
    // Tailwind's optimized output is reparsed with the input filename, retaining
    // source metadata for generated keyframes that Vite's URL rewriter needs.
    // Keep dev CSS readable; production retains Tailwind's minification.
    '@tailwindcss/postcss': {
      optimize: { minify: process.env.NODE_ENV === 'production' },
    },
    autoprefixer: {},
  },
}
