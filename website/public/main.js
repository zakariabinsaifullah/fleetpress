// FleetPress website: download links from the latest GitHub release, the visitor's own
// system first, the star count, and a gentle reveal on scroll. Works without it too:
// every download button already points to the releases page.
(() => {
  const REPO = "zakariabinsaifullah/fleetpress";

  // ---- which system is this? ----
  const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
  const ua = navigator.userAgent || "";
  const os =
    /mac/i.test(platform) || /Mac OS X/.test(ua)
      ? "mac"
      : /win/i.test(platform) || /Windows/.test(ua)
        ? "windows"
        : /linux|x11/i.test(platform + ua) && !/Android/.test(ua)
          ? "linux"
          : null;
  const OS_NAME = { mac: "macOS", windows: "Windows", linux: "Linux" };

  if (os) {
    const card = document.querySelector(`.dl[data-os="${os}"]`);
    if (card) {
      card.classList.add("recommended");
      const mine = card.querySelector(".mine");
      if (mine) mine.hidden = false;
      // Show the visitor's own system first.
      card.parentElement.prepend(card);
    }
    const hero = document.querySelector("[data-primary-download] span");
    if (hero) hero.textContent = `Download for ${OS_NAME[os]}`;
  }

  // ---- links from the latest release ----
  fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: "application/vnd.github+json" } })
    .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
    .then((release) => {
      const assets = release.assets || [];
      document.querySelectorAll("[data-asset]").forEach((link) => {
        const suffix = link.getAttribute("data-asset");
        const asset = assets.find((item) => item.name.endsWith(suffix));
        if (asset) {
          link.href = asset.browser_download_url;
          const size = Math.round(asset.size / 1048576);
          if (size > 0) link.title = `${asset.name} · ${size} MB`;
        }
      });
      const version = (release.tag_name || "").replace(/^v/, "");
      if (version) {
        document.querySelectorAll("[data-version]").forEach((node) => {
          node.textContent = `Version ${version}`;
        });
      }
      // The hero button goes straight to the visitor's installer.
      if (os) {
        const preferred = document.querySelector(`.dl[data-os="${os}"] .files .btn.primary`);
        const hero = document.querySelector("[data-primary-download]");
        if (preferred && hero && preferred.href.includes("/download/")) hero.href = preferred.href;
      }
    })
    .catch(() => {
      /* Keep the releases-page links. */
    });

  // ---- star count ----
  fetch(`https://api.github.com/repos/${REPO}`)
    .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
    .then((repo) => {
      const stars = document.querySelector("[data-stars]");
      if (stars && typeof repo.stargazers_count === "number") {
        stars.textContent = `★ ${repo.stargazers_count}`;
        stars.hidden = false;
      }
    })
    .catch(() => {});

  // ---- reveal on scroll ----
  const items = document.querySelectorAll(".reveal");
  if ("IntersectionObserver" in window) {
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("in");
            observer.unobserve(entry.target);
          }
        });
      },
      { rootMargin: "0px 0px -8% 0px" },
    );
    items.forEach((item) => observer.observe(item));
  } else {
    items.forEach((item) => item.classList.add("in"));
  }
})();
