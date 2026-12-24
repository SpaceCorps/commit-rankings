// Writes the whole static site into OUT_DIR from the data `rankings export` wrote to EXPORT_DIR:
// HTML pages, a Markdown twin of each, and the files agents and search engines look for.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { render } from "../build/server/pages.js";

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

const manifest = JSON.parse(readFileSync(join(root, "build/client/manifest.json"), "utf8"))[
  "src/main.js"
];
// The design system's dark colours are on a class, which has to be set before anything is drawn.
const DARK = `<script>{const m=matchMedia("(prefers-color-scheme:dark)"),s=()=>document.documentElement.classList.toggle("dark",m.matches);m.addEventListener("change",s);s()}</script>`;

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

function shell({ path, title, description, view, props, data, noindex }) {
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
${DARK}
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
${render(view, { name: NAME, path }, props)}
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
      view: "Home",
      props: { lead, places },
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
  const everywhere = entry.location === "worldwide";
  const counted = !data
    ? ""
    : everywhere
      ? `Ranks ${number(data.considered)} developers: the most-followed on GitHub and everyone collected for a country or region.`
      : `Counts the ${number(data.considered)} most-followed of ${number(data.total_users)} users, which takes at least ${number(data.min_followers)} followers.`;
  const facts = data
    ? `${counted} ${number(data.judged)} of the listed developers have had their commits checked.`
    : "This ranking is still being collected from GitHub.";

  // Real commits, all commits and features are always shown; another metric gets its own column.
  const columns = [
    { label: "Real commits", field: "real_commits", extra: false },
    { label: "All commits", field: "commits", extra: true },
    { label: "Features shipped", field: "features_shipped", extra: false },
  ];
  // `extra` columns are left out on phones, where there is room for two.
  if (!columns.some((c) => c.field === metric.field)) {
    columns[2].extra = true;
    columns.push({ label: metric.label, field: metric.field, extra: false });
  }
  for (const c of columns) if (c.field === metric.field) c.extra = false;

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
      view: "Ranking",
      props: {
        heading,
        location: entry.location,
        metric,
        metrics: METRICS,
        facts: {
          text: facts,
          updated: data && { iso: data.generated, day: day(data.generated) },
        },
        users: users.map((u) => ({ ...u, discounts: discounts(u) })),
        recheck: RECHECK,
        orgs,
        columns,
        collected: Boolean(data),
        badge: `[![My rank](${badge})](${SITE}${path})`,
      },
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
    "The developer's commits haven't been judged yet, so all of them count for now. The busiest developers are judged first, and everyone is judged again about every two months.",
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
      view: "Faq",
      props: { entries: FAQ },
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
      view: "Developers",
      props: { intro, api: API },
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
cpSync(join(root, "build/client/assets"), join(OUT, "assets"), { recursive: true });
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
    view: "NotFound",
  }),
);
write("404.md", `# Page not found\n\nSee ${SITE}/llms.txt for what is here.\n`);
agentFiles();
console.log(`wrote ${pages.length} pages to ${OUT}`);
