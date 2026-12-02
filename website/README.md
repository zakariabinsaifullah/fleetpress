# FleetPress website

The site at https://fleetpress.devzakaria.com: plain HTML, CSS and a little JavaScript in
`public/`, served as static assets by a Cloudflare Worker (`wrangler.jsonc`).

```bash
cd website
npx wrangler@4.170.0 dev      # preview locally
npx wrangler@4.170.0 deploy   # publish (needs a Cloudflare login with access to the domain)
```

The download buttons ask the GitHub API for the latest release and link straight to its
installers; without JavaScript they open the releases page. Fonts and images are served by
the site itself.
