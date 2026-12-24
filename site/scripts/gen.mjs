// Writes the whole static site into OUT_DIR from the data `rankings export` wrote to EXPORT_DIR:
// HTML pages, a Markdown twin of each, and the files agents and search engines look for.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const EXPORT = resolve(process.env.EXPORT_DIR ?? join(root, "../export"));
const OUT = resolve(process.env.OUT_DIR ?? join(root, "dist"));
const SITE = (process.env.SITE_URL ?? "https://mostactivedevs.com").replace(/\/$/, "");
const NAME = process.env.SITE_NAME ?? "Most Active Devs";
const CONTACT = process.env.CONTACT ?? "";

const DESCRIPTION =
  "GitHub developers in each country ranked by real commits and features shipped over the last year. " +
  "Nobody is removed for committing a lot; automated commits are not counted as real.";

export const METRICS = [
  {
    key: "real",
    path: "",
    label: "Real commits",
    field: "real_commits",
    about:
      "Ranked by public commits over the last year, leaving out the share a model judged automated.",
  },
  {
    key: "features",
    path: "features/",
    label: "Features shipped",
    field: "features_shipped",
    about:
      "Ranked by features shipped over the last year, estimated from merged pull requests and commits.",
  },
  {
    key: "commits",
    path: "commits/",
    label: "All commits",
    field: "commits",
    about: "Ranked by every public commit over the last year, automated or not.",
  },
  {
    key: "public",
    path: "public/",
    label: "Public contributions",
    field: "public_contributions",
    about: "Ranked by commits, pull requests, issues and reviews in public over the last year.",
  },
  {
    key: "all",
    path: "all/",
    label: "All contributions",
    field: "all_contributions",
    about: "Ranked by all contributions, including private ones for developers who show them.",
  },
];

const RECHECK =
  process.env.RECHECK_URL ??
  "https://github.com/SpaceCorps/commit-rankings/issues/new?template=recheck.yml";

const PATTERNS = {
  scheduled_job: "scheduled jobs",
  bot: "bot commits",
  data_dump: "data dumps",
  generated_or_mirrored: "generated or mirrored",
  streak_filling: "streak filling",
  scripted_repeat: "scripted repeats",
};

// What was taken out of a developer's commits, and how sure the model was.
const discounts = (u) =>
  (u.patterns ?? [])
    .filter((p) => p.applied && p.share >= 0.005)
    .map(
      (p) =>
        `−${Math.round(p.share * 100)}% ${PATTERNS[p.kind] ?? "automated"} (${p.certainty}% sure)`,
    );

const manifest = JSON.parse(readFileSync(join(root, "build/manifest.json"), "utf8"))["src/main.js"];

const read = (path, fallback) =>
  existsSync(join(EXPORT, path)) ? JSON.parse(readFileSync(join(EXPORT, path), "utf8")) : fallback;

const write = (path, text) => {
  const file = join(OUT, path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
};

const esc = (s) =>
  String(s).replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
const number = (n) => (n == null ? "–" : n.toLocaleString("en-US"));
const day = (iso) =>
  new Date(iso).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
const place = (l) => (l.location === "worldwide" ? "worldwide" : `in ${l.title}`);

const pages = []; // { path, lastmod }

function shell({ path, title, description, body, data, noindex }) {
  const full = path === "/" ? `${NAME}: ${title}` : `${title} · ${NAME}`;
  const ld = data
    ? `<script type="application/ld+json">${JSON.stringify(data).replace(/</g, "\\u003c")}</script>`
    : "";
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${esc(full)}</title>
<meta name="description" content="${esc(description)}">
${
  noindex
    ? '<meta name="robots" content="noindex">'
    : `<link rel="canonical" href="${SITE}${path}">
<link rel="alternate" type="text/markdown" href="${SITE}${path}index.md">
<meta property="og:url" content="${SITE}${path}">`
}
<meta property="og:site_name" content="${esc(NAME)}">
<meta property="og:type" content="website">
<meta property="og:title" content="${esc(full)}">
<meta property="og:description" content="${esc(description)}">
<meta name="twitter:card" content="summary">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
${(manifest.css ?? []).map((c) => `<link rel="stylesheet" href="/${c}">`).join("\n")}
<script type="module" src="/${manifest.file}"></script>
${ld}
</head>
<body>
<header class="site"><a class="brand" href="/">${esc(NAME)}</a>
<nav><a href="/worldwide/">Worldwide</a><a href="/faq/">FAQ</a><a href="/developers/">API</a></nav></header>
<main>
${body}
</main>
<footer><p>Counts come from GitHub's public API. Not affiliated with GitHub. Inspired by <a href="https://committers.top">committers.top</a>.</p></footer>
</body>
</html>
`;
}

function page(options, markdown) {
  const { path, lastmod } = options;
  write(join(path, "index.html"), shell(options));
  write(join(path, "index.md"), markdown.trim() + "\n");
  pages.push({ path, lastmod });
}

function home(index) {
  const places = index
    .filter((l) => l.location !== "worldwide")
    .sort((a, b) => a.title.localeCompare(b.title, "en"));
  const lead = "GitHub developers ranked by real commits and features shipped over the last year.";
  page(
    {
      path: "/",
      title: "the most active GitHub developers by country",
      description: DESCRIPTION,
      data: {
        "@context": "https://schema.org",
        "@type": "WebSite",
        name: NAME,
        url: `${SITE}/`,
        description: DESCRIPTION,
      },
      body: `<h1>Who are the most active developers on GitHub?</h1>
<p class="lead">${lead} Nobody is removed for committing a lot, and automated commits don't count as real.</p>
<p><a class="button" href="/worldwide/">See the worldwide ranking</a></p>
<div class="find"><label for="filter">Find a country or region</label><input id="filter" type="search" autocomplete="off"></div>
<ul id="places">
${places.map((l) => `<li><a href="/${l.location}/">${esc(l.title)}</a>${l.top ? `<span>${esc(l.top)}</span>` : ""}</li>`).join("\n")}
</ul>
<p id="none" hidden>No country or region matches.</p>`,
    },
    `# ${NAME}

${lead} ${DESCRIPTION}

- [Worldwide](${SITE}/worldwide/index.md)
${places.map((l) => `- [${l.title}](${SITE}/${l.location}/index.md)`).join("\n")}
`,
  );
}

function ranking(entry, data, metric) {
  const path = `/${entry.location}/${metric.path}`;
  const heading = `Most active GitHub developers ${place(entry)}`;
  const title = metric.key === "real" ? heading : `${heading} by ${metric.label.toLowerCase()}`;
  const users = data?.rankings[metric.key].users ?? [];
  const orgs = data?.rankings[metric.key].organizations ?? [];
  const description = `The top developers ${place(entry)} on GitHub. ${metric.about}`;
  const tabs = `<nav class="tabs" aria-label="Ranked by">${METRICS.map(
    (m) =>
      `<a href="/${entry.location}/${m.path}"${m === metric ? ' aria-current="page"' : ""}>${m.label}</a>`,
  ).join("")}</nav>`;
  const everywhere = entry.location === "worldwide";
  const counted = !data
    ? ""
    : everywhere
      ? `Ranks ${number(data.considered)} developers: the most-followed on GitHub and everyone collected for a country or region.`
      : `Counts the ${number(data.considered)} most-followed of ${number(data.total_users)} users, which takes at least ${number(data.min_followers)} followers.`;
  const facts = data
    ? `${counted} ${number(data.judged)} of the listed developers have had their commits checked. Updated <time datetime="${data.generated}">${day(data.generated)}</time>.`
    : "This ranking is still being collected from GitHub.";

  // Real commits, all commits and features are always shown; another metric gets its own column.
  const columns = [
    { label: "Real commits", field: "real_commits", extra: false },
    { label: "All commits", field: "commits", extra: true },
    { label: "Features shipped", field: "features_shipped", extra: false },
  ];
  if (!columns.some((c) => c.field === metric.field))
    columns.push({ label: metric.label, field: metric.field, extra: false });
  for (const c of columns) if (c.field === metric.field) c.extra = false;

  const cell = (u, c) => {
    const unchecked =
      c.field === "real_commits" && !u.judged ? '<span class="tag">not checked</span>' : "";
    return `<td class="num${c.field === metric.field ? " count" : ""}${c.extra ? " extra" : ""}">${number(u[c.field])}${unchecked}</td>`;
  };
  const rows = users
    .map(
      (u) => `<tr id="u-${esc(u.login)}"><td class="num rank">${u.rank}</td>
<td><a class="user" href="https://github.com/${esc(u.login)}"><img src="${esc(u.avatar_url)}${u.avatar_url.includes("?") ? "&amp;" : "?"}s=80" width="40" height="40" alt="" loading="lazy"><span><b>${esc(u.login)}</b>${u.name ? `<small>${esc(u.name)}</small>` : ""}${u.worldwide_rank ? `<span class="tag world">#${u.worldwide_rank} worldwide</span>` : ""}</span></a>${discounts(
        u,
      )
        .map((d) => `<span class="tag discount">${esc(d)}</span>`)
        .join("")}</td>
${columns.map((c) => cell(u, c)).join("")}</tr>`,
    )
    .join("\n");
  const table = users.length
    ? `<table class="users"><thead><tr><th class="num">Rank</th><th>Developer</th>${columns.map((c) => `<th class="num${c.extra ? " extra" : ""}">${c.label}</th>`).join("")}</tr></thead>
<tbody>
${rows}
</tbody></table>`
    : data
      ? "<p>No developer here has been checked yet.</p>"
      : "";
  const badge = `${SITE}/badge/${entry.location}/${metric.key}/USERNAME.svg`;

  page(
    {
      path,
      title,
      description,
      lastmod: data?.generated.slice(0, 10),
      noindex: !data,
      data: users.length
        ? {
            "@context": "https://schema.org",
            "@type": "ItemList",
            name: title,
            url: `${SITE}${path}`,
            itemListElement: users.slice(0, 25).map((u) => ({
              "@type": "ListItem",
              position: u.rank,
              item: { "@type": "Person", name: u.login, url: `https://github.com/${u.login}` },
            })),
          }
        : null,
      body: `<h1>${esc(heading)}</h1>
<p class="lead">${metric.about}</p>
<p class="facts">${facts} <a href="/faq/#missing">Not listed?</a></p>
${tabs}
${table}
${orgs.length ? `<h2>Organizations</h2><table class="orgs"><thead><tr><th>Organization</th><th class="num">Members listed</th></tr></thead><tbody>${orgs.map((o) => `<tr><td><a href="https://github.com/${esc(o.login)}">${esc(o.login)}</a></td><td class="num">${o.members}</td></tr>`).join("")}</tbody></table>` : ""}
<p>Are your figures wrong? <a href="${esc(RECHECK)}">Ask for a re-check</a>.</p>
<h2>Add your rank to your profile</h2>
<p>Put this in your README, with your GitHub login in lowercase in place of USERNAME:</p>
<pre><code>[![My rank](${badge})](${SITE}${path})</code></pre>
<p>The same data is in <a href="/api/${entry.location}.json">JSON</a>.</p>`,
    },
    // Display names are left out: they are free text, and this is read by agents.
    `# ${title}

${metric.about} ${data ? `Updated ${day(data.generated)}. JSON: ${SITE}/api/${entry.location}.json` : "Not collected yet."}

| Rank | Developer | ${columns.map((c) => c.label).join(" | ")} |${everywhere ? "" : " Worldwide rank |"}
|---:|---|${columns.map(() => "---:|").join("")}${everywhere ? "" : "---:|"}
${users.map((u) => `| ${u.rank} | [${u.login}](https://github.com/${u.login}) | ${columns.map((c) => number(u[c.field])).join(" | ")} |${everywhere ? "" : ` ${u.worldwide_rank ?? "–"} |`}`).join("\n")}
`,
  );
}

const FAQ = [
  [
    "counts",
    "What are real commits?",
    "A developer's public commits over the last year, minus the share that looks automated: scheduled jobs, bots, data dumps, mirrored or generated content and empty streak filling. A language model reads a sample of commit messages and sizes from across the year and labels them, so the number is an estimate, and it can be wrong. Code written with an AI assistant or agent counts as real.",
  ],
  [
    "features",
    "What are features shipped?",
    "Changes that give users of the software something new. The model reads the titles of merged public pull requests, and commit messages in repositories without them. Fixes, refactors, docs, tests and dependency updates don't count. It's an estimate too.",
  ],
  [
    "removed",
    "Is anyone removed for committing too much?",
    "No. Every developer keeps their place in the All commits ranking with GitHub's full count. Automated commits only lower the Real commits figure.",
  ],
  [
    "certainty",
    "How sure does the model have to be?",
    "Each pattern of automation it finds gets a certainty from 0 to 100. Commits are only taken out at 80 or above; below that they still count. Developer rows show what was taken out and how sure the model was.",
  ],
  [
    "recheck",
    "Can I have my figures checked again?",
    `Yes. Open a re-check request at ${RECHECK} while signed in as the account in question. It is a public GitHub issue, and it only ever applies to whoever opens it. Listed developers get one every 30 days, judged on twice as many commits.`,
  ],
  [
    "unchecked",
    'What does "not checked" mean?',
    "The developer's commits haven't been judged yet, so all of them count for now. The busiest developers are judged first, and everyone is judged again about once a month.",
  ],
  [
    "worldwide",
    "Who is in the worldwide ranking?",
    "The most-followed users on GitHub, with or without a location, and everyone collected for any country or region. A country page marks developers who are also in the worldwide top 256.",
  ],
  [
    "missing",
    "Why am I not listed?",
    "GitHub can't sort users by commits, so each ranking takes the most-followed users of a place and ranks those. Each page says how many followers that takes, and lists the top 256. Your GitHub profile's location also has to name the country or one of its larger cities.",
  ],
  [
    "twice",
    "Why is someone listed in several countries?",
    "Locations on GitHub are free text. Someone who names several places is ranked in each.",
  ],
  ...(CONTACT
    ? [
        [
          "removal",
          "How do I get removed or dispute a figure?",
          `Write to ${CONTACT} with your GitHub login.`,
        ],
      ]
    : []),
];

function faq() {
  page(
    {
      path: "/faq/",
      title: "FAQ",
      description:
        "How real commits and features shipped are worked out, and why someone may be missing.",
      data: {
        "@context": "https://schema.org",
        "@type": "FAQPage",
        mainEntity: FAQ.map(([, q, a]) => ({
          "@type": "Question",
          name: q,
          acceptedAnswer: { "@type": "Answer", text: a },
        })),
      },
      body: `<h1>FAQ</h1>\n${FAQ.map(([id, q, a]) => `<h2 id="${id}">${esc(q)}</h2>\n<p>${esc(a)}</p>`).join("\n")}`,
    },
    `# FAQ\n\n${FAQ.map(([, q, a]) => `## ${q}\n\n${a}`).join("\n\n")}`,
  );
}

const API = [
  ["/api/locations.json", "Every country and region, with its slug and when it was last updated."],
  [
    "/api/{location}.json",
    "One place's rankings by real commits, features shipped, all commits, public and all contributions.",
  ],
  [
    "/badge/{location}/{metric}/{login}.svg",
    "A rank badge for a listed developer. Metric is real, features, commits, public or all. Login in lowercase.",
  ],
];

function developers() {
  const intro = "The data is static JSON. No key is needed, and any origin may read it.";
  page(
    {
      path: "/developers/",
      title: "API and agent access",
      description: "Read the rankings as JSON, Markdown or an OpenAPI description.",
      body: `<h1>API and agent access</h1>
<p class="lead">${intro}</p>
<ul>${API.map(([p, d]) => `<li><code>${p}</code>: ${d}</li>`).join("")}</ul>
<p>Also: <a href="/openapi.json">OpenAPI description</a>, <a href="/llms.txt">llms.txt</a>, and a Markdown version of every page at its address plus <code>index.md</code>.</p>`,
    },
    `# API and agent access\n\n${intro}\n\n${API.map(([p, d]) => `- \`${SITE}${p}\`: ${d}`).join("\n")}\n\nOpenAPI: ${SITE}/openapi.json`,
  );
}

function agentFiles() {
  write(
    "llms.txt",
    `# ${NAME}

> ${DESCRIPTION}

Use this site to find the most active GitHub developers in a country or region, or a developer's rank there.
"Real commits" and "features shipped" are model estimates from a sample; "all commits" is GitHub's own count.

## Data

- [List of places](${SITE}/api/locations.json): slugs for every country and region
- [One place](${SITE}/api/sweden.json): replace "sweden" with a slug
- [OpenAPI](${SITE}/openapi.json)

## Pages

- [Worldwide](${SITE}/worldwide/index.md)
- [All places](${SITE}/index.md)
- [FAQ: how the figures are worked out](${SITE}/faq/index.md)
`,
  );
  const skill = `---
name: mostactivedevs
description: Look up the most active GitHub developers by country, their real commits and features shipped, from ${NAME}. Use when asked who the top or most active developers are somewhere.
---

# ${NAME}

1. Get the slug of the place from ${SITE}/api/locations.json (\`worldwide\` is everyone).
2. Fetch ${SITE}/api/<slug>.json. \`rankings.real.users\` is ordered by real commits, \`rankings.features.users\`
   by features shipped and \`rankings.commits.users\` by GitHub's full commit count. On a country,
   \`worldwide_rank\` is set for developers who are also in the worldwide top 256.
3. Say that real commits and features shipped are estimates, and give the \`generated\` date.

Only the most-followed users of a place are considered, and the top 256 are listed.
`;
  write(".well-known/agent-skills/mostactivedevs/SKILL.md", skill);
  write(
    ".well-known/agent-skills/index.json",
    JSON.stringify(
      {
        $schema: "https://schemas.agentskills.io/discovery/0.2.0/schema.json",
        skills: [
          {
            name: "mostactivedevs",
            type: "skill-md",
            description: "Look up the most active GitHub developers by country.",
            url: `${SITE}/.well-known/agent-skills/mostactivedevs/SKILL.md`,
            digest: `sha256:${createHash("sha256").update(skill).digest("hex")}`,
          },
        ],
      },
      null,
      2,
    ),
  );
  write(
    ".well-known/api-catalog",
    JSON.stringify({
      linkset: [
        {
          anchor: `${SITE}/api/`,
          "service-desc": [
            { href: `${SITE}/openapi.json`, type: "application/vnd.oai.openapi+json;version=3.1" },
          ],
          "service-doc": [{ href: `${SITE}/developers/`, type: "text/html" }],
        },
      ],
    }),
  );
  const get = (summary, parameters = []) => ({
    get: {
      summary,
      parameters,
      responses: { 200: { description: "OK", content: { "application/json": {} } } },
    },
  });
  write(
    "openapi.json",
    JSON.stringify(
      {
        openapi: "3.1.0",
        info: { title: NAME, version: "1", description: DESCRIPTION },
        servers: [{ url: SITE }],
        paths: {
          "/api/locations.json": get("Every country and region"),
          "/api/{location}.json": get("One place's rankings", [
            {
              name: "location",
              in: "path",
              required: true,
              schema: { type: "string" },
              example: "sweden",
            },
          ]),
        },
      },
      null,
      2,
    ),
  );
  write("robots.txt", `User-agent: *\nAllow: /\n\nSitemap: ${SITE}/sitemap.xml\n`);
  write(
    "sitemap.xml",
    `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${pages
  // Pages without data yet are noindex and left out.
  .filter((p) => p.lastmod || ["/", "/faq/", "/developers/"].includes(p.path))
  .map(
    (p) =>
      `<url><loc>${SITE}${p.path}</loc>${p.lastmod ? `<lastmod>${p.lastmod}</lastmod>` : ""}</url>`,
  )
  .join("\n")}
</urlset>
`,
  );
}

rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });
cpSync(join(root, "build/assets"), join(OUT, "assets"), { recursive: true });
cpSync(join(root, "public"), OUT, { recursive: true });
for (const dir of ["api", "badge"]) {
  if (existsSync(join(EXPORT, dir))) cpSync(join(EXPORT, dir), join(OUT, dir), { recursive: true });
}

const index = read("api/locations.json", [{ location: "worldwide", title: "Worldwide" }]);
if (!existsSync(join(OUT, "api/locations.json")))
  write("api/locations.json", JSON.stringify(index));
home(index);
for (const entry of index) {
  const data = read(`api/${entry.location}.json`, null);
  for (const metric of METRICS) ranking(entry, data, metric);
}
faq();
developers();
write(
  "404.html",
  shell({
    path: "/404",
    title: "Page not found",
    description: "There is nothing here.",
    noindex: true,
    body: '<h1>Page not found</h1><p class="lead">Try <a href="/">the list of countries and regions</a>.</p>',
  }),
);
write("404.md", `# Page not found\n\nSee ${SITE}/llms.txt for what is here.\n`);
agentFiles();
console.log(`wrote ${pages.length} pages to ${OUT}`);
