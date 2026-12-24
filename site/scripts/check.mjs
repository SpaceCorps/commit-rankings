// Builds the site from a small made-up export and checks what comes out. Run `vp build` first.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const dir = mkdtempSync(join(tmpdir(), "site-check-"));
const out = join(dir, "out");
const user = (rank, login, extra) => ({
  rank,
  login,
  name: '<script>alert("x")</script>',
  avatar_url: "/favicon.svg",
  followers: 5,
  real_commits: 10,
  commits: 2000,
  features_shipped: null,
  public_contributions: 3,
  all_contributions: 4,
  judged: false,
  ...extra,
});
const users = [
  user(1, "Ada", {
    judged: true,
    features_shipped: 7,
    worldwide_rank: 12,
    patterns: [
      { kind: "data_dump", certainty: 93, share: 0.4, applied: true },
      { kind: "bot", certainty: 40, share: 0.2, applied: false },
    ],
  }),
  user(2, "bot"),
];
const ranked = { users, organizations: [{ login: "acme", members: 2 }] };
mkdirSync(join(dir, "export/api"), { recursive: true });
writeFileSync(
  join(dir, "export/api/locations.json"),
  JSON.stringify([
    { location: "worldwide", title: "Worldwide" },
    { location: "sweden", title: "Sweden", generated: "2026-12-01T10:00:00Z", top: "Ada" },
  ]),
);
writeFileSync(
  join(dir, "export/api/sweden.json"),
  JSON.stringify({
    generated: "2026-12-01T10:00:00Z",
    total_users: 9000,
    considered: 1000,
    min_followers: 5,
    judged: 1,
    rankings: { real: ranked, features: ranked, commits: ranked, public: ranked, all: ranked },
  }),
);
execFileSync("node", [join(import.meta.dirname, "gen.mjs")], {
  env: { ...process.env, EXPORT_DIR: join(dir, "export"), OUT_DIR: out },
});
const text = (path) => readFileSync(join(out, path), "utf8");

const page = text("sweden/index.html");
assert.ok(
  page.includes('id="u-Ada"') && page.includes("Features shipped") && page.includes("not checked"),
);
assert.ok(!page.includes("<script>alert"), "names are escaped");
assert.ok(
  text("sweden/index.md").includes("| 1 | [Ada](https://github.com/Ada) | 10 | 2,000 | 7 | 12 |"),
);
assert.ok(page.includes("#12 worldwide"));
assert.ok(page.includes("−40% data dumps (93% sure)") && !page.includes("bot commits"));
assert.ok(page.includes("template=recheck.yml"));
assert.ok(page.includes('data-slot="card"'), "pages are made of the design system's components");
assert.ok(!text("sweden/index.md").includes("alert"));
assert.ok(text("sweden/all/index.html").includes("All contributions</th>"));
assert.ok(text("worldwide/index.html").includes("noindex"));
assert.ok(
  text("sitemap.xml").includes("/sweden/features/") && !text("sitemap.xml").includes("/worldwide/"),
);
const skill = text(".well-known/agent-skills/mostactivedevs/SKILL.md");
const { skills } = JSON.parse(text(".well-known/agent-skills/index.json"));
assert.equal(skills[0].digest, `sha256:${createHash("sha256").update(skill).digest("hex")}`);
for (const path of [
  "llms.txt",
  "openapi.json",
  "robots.txt",
  "404.html",
  "api/sweden.json",
  "faq/index.md",
])
  text(path);
rmSync(dir, { recursive: true });
console.log("site check passed");
