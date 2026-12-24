// The pages' contents, made of the SpaceCorps design system's components (https://storybook.spacecorps.tech)
// and rendered to plain HTML by scripts/gen.mjs. Nothing here runs in the browser.
import {
  Avatar,
  Badge,
  Button,
  Card,
  cn,
  Input,
  Label,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  typeScale,
} from "@spacecorps/components/ui";
import { renderToStaticMarkup } from "react-dom/server";

const number = (n) => (n == null ? "–" : n.toLocaleString("en-US"));
const link = "underline underline-offset-4 hover:decoration-2";

const Title = ({ children }) => <h1 className={cn(typeScale.display, "mt-10")}>{children}</h1>;
const Lead = ({ children }) => (
  <p className="mt-3 max-w-2xl text-lg text-muted-foreground text-pretty">{children}</p>
);
const Heading = (props) => <h2 {...props} className={cn(typeScale.section, "mt-10 scroll-mt-6")} />;
const Text = (props) => <p {...props} className="mt-3 max-w-2xl" />;
const Code = ({ children }) => (
  <code className="rounded-selector bg-muted px-1.5 py-0.5 font-mono text-sm">{children}</code>
);

function Layout({ name, path, children }) {
  const nav = [
    ["/worldwide/", "Worldwide"],
    ["/faq/", "FAQ"],
    ["/developers/", "API"],
  ];
  return (
    <div className="mx-auto max-w-5xl px-4">
      <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-1 border-b py-3">
        <a className={cn(typeScale.title, "hover:underline")} href="/">
          {name}
        </a>
        <nav aria-label="Site" className="-mx-3 flex">
          {nav.map(([href, label]) => (
            <Button key={href} asChild variant="ghost" size="sm" className="text-sm">
              <a href={href} aria-current={href === path ? "page" : undefined}>
                {label}
              </a>
            </Button>
          ))}
        </nav>
      </header>
      <main>{children}</main>
      <footer className="mt-12 border-t py-6 text-sm text-muted-foreground">
        Counts come from GitHub's public API. Not affiliated with GitHub. Inspired by{" "}
        <a className={link} href="https://committers.top">
          committers.top
        </a>
        .
      </footer>
    </div>
  );
}

function Home({ lead, places }) {
  return (
    <>
      <Title>Who are the most active developers on GitHub?</Title>
      <Lead>
        {lead} Nobody is removed for committing a lot, and automated commits don't count as real.
      </Lead>
      <Button asChild size="lg" className="mt-6">
        <a href="/worldwide/">See the worldwide ranking</a>
      </Button>
      <div className="mt-10 mb-4 max-w-sm">
        <Label htmlFor="filter">Find a country or region</Label>
        <Input id="filter" type="search" autoComplete="off" density="Large" className="mt-2" />
      </div>
      <ul id="places" className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-2">
        {places.map((l) => (
          <li key={l.location}>
            <Card className="relative h-full px-3 py-2 shadow-none transition-colors hover:bg-accent">
              <a
                className="font-medium after:absolute after:inset-0 after:rounded-box"
                href={`/${l.location}/`}
              >
                {l.title}
              </a>
              {l.top ? (
                <span className="block truncate text-sm text-muted-foreground">{l.top}</span>
              ) : null}
            </Card>
          </li>
        ))}
      </ul>
      <p id="none" hidden>
        No country or region matches.
      </p>
    </>
  );
}

function Developer({ user }) {
  const size = user.avatar_url.includes("?") ? "&s=80" : "?s=80";
  return (
    <a className="group flex items-center gap-2 sm:gap-3" href={`https://github.com/${user.login}`}>
      {/* The library's AvatarImage only appears once a script has loaded it. */}
      <Avatar className="bg-muted max-sm:size-7">
        <img
          className="size-full"
          src={user.avatar_url + size}
          width="40"
          height="40"
          alt=""
          loading="lazy"
        />
      </Avatar>
      <span className="min-w-0 wrap-anywhere">
        <span className="block font-medium group-hover:underline">{user.login}</span>
        {user.name ? <span className="block text-muted-foreground">{user.name}</span> : null}
        {user.worldwide_rank ? (
          <Badge variant="secondary" className="mt-1 max-sm:px-1 max-sm:whitespace-normal">
            #{user.worldwide_rank} worldwide
          </Badge>
        ) : null}
        {user.discounts.map((d) => (
          <span key={d} className="block text-xs text-muted-foreground">
            {d}
          </span>
        ))}
      </span>
    </a>
  );
}

function Users({ users, columns, sorted }) {
  const cell = (c) =>
    cn(
      "w-0 text-right tabular-nums max-sm:px-1 max-sm:last:pr-2 sm:w-auto",
      c.extra && "max-sm:hidden",
    );
  return (
    <Card className="mt-4 overflow-hidden">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead className="w-10 text-right max-sm:px-1 sm:w-14">Rank</TableHead>
            <TableHead>Developer</TableHead>
            {columns.map((c) => (
              <TableHead key={c.field} className={cell(c)}>
                {c.label}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {users.map((u) => (
            <TableRow key={u.login} id={`u-${u.login}`} className="target:bg-accent">
              <TableCell className="text-right text-muted-foreground tabular-nums max-sm:px-1">
                {u.rank}
              </TableCell>
              <TableCell className="max-sm:px-1">
                <Developer user={u} />
              </TableCell>
              {columns.map((c) => (
                <TableCell
                  key={c.field}
                  className={cn(cell(c), c.field === sorted && "font-semibold")}
                >
                  {number(u[c.field])}
                  {c.field === "real_commits" && !u.judged ? (
                    <span className="block text-xs font-normal text-muted-foreground">
                      not checked
                    </span>
                  ) : null}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  );
}

function Organizations({ orgs }) {
  return (
    <>
      <Heading>Organizations</Heading>
      <Card className="mt-3 max-w-md overflow-hidden">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="pl-4">Organization</TableHead>
              <TableHead className="pr-4 text-right">Members listed</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {orgs.map((o) => (
              <TableRow key={o.login}>
                <TableCell className="pl-4">
                  <a className="hover:underline" href={`https://github.com/${o.login}`}>
                    {o.login}
                  </a>
                </TableCell>
                <TableCell className="pr-4 text-right tabular-nums">{o.members}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>
    </>
  );
}

function Ranking({
  heading,
  location,
  metric,
  metrics,
  facts,
  users,
  orgs,
  columns,
  collected,
  badge,
  recheck,
}) {
  return (
    <>
      <Title>{heading}</Title>
      <Lead>{metric.about}</Lead>
      <p className="mt-3 max-w-2xl text-sm text-muted-foreground">
        {facts.text}
        {facts.updated ? (
          <>
            {" "}
            Updated <time dateTime={facts.updated.iso}>{facts.updated.day}</time>.
          </>
        ) : null}{" "}
        <a className={link} href="/faq/#missing">
          Not listed?
        </a>
      </p>
      {/* Links between pages, so buttons rather than the library's Tabs, which switch panels. */}
      <nav aria-label="Ranked by" className="mt-6 flex flex-wrap gap-1">
        {metrics.map((m) => (
          <Button
            key={m.key}
            asChild
            size="sm"
            variant={m.key === metric.key ? "default" : "outline"}
            className="text-sm"
          >
            <a
              href={`/${location}/${m.path}`}
              aria-current={m.key === metric.key ? "page" : undefined}
            >
              {m.label}
            </a>
          </Button>
        ))}
      </nav>
      {users.length ? <Users users={users} columns={columns} sorted={metric.field} /> : null}
      {collected && !users.length ? <Text>No developer here has been checked yet.</Text> : null}
      {orgs.length ? <Organizations orgs={orgs} /> : null}
      <Text>
        Are your figures wrong?{" "}
        <a className={link} href={recheck}>
          Ask for a re-check
        </a>
        .
      </Text>
      <Heading>Add your rank to your profile</Heading>
      <Text>
        Put this in your README, with your GitHub login in lowercase in place of USERNAME:
      </Text>
      <Card className="mt-3 bg-muted shadow-none">
        <pre className="overflow-x-auto p-4 font-mono text-sm">
          <code>{badge}</code>
        </pre>
      </Card>
      <Text>
        The same data is in{" "}
        <a className={link} href={`/api/${location}.json`}>
          JSON
        </a>
        .
      </Text>
    </>
  );
}

const Faq = ({ entries }) => (
  <>
    <Title>FAQ</Title>
    {entries.map(([id, question, answer]) => (
      <section key={id}>
        <Heading id={id}>{question}</Heading>
        <Text>{answer}</Text>
      </section>
    ))}
  </>
);

const Developers = ({ intro, api }) => (
  <>
    <Title>API and agent access</Title>
    <Lead>{intro}</Lead>
    <Card className="mt-6 overflow-hidden">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead className="pl-4">Address</TableHead>
            <TableHead className="pr-4">What</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {api.map(([address, what]) => (
            <TableRow key={address}>
              <TableCell className="pl-4 max-sm:wrap-anywhere sm:whitespace-nowrap">
                <Code>{address}</Code>
              </TableCell>
              <TableCell className="pr-4">{what}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
    <Text>
      Also:{" "}
      <a className={link} href="/openapi.json">
        OpenAPI description
      </a>
      ,{" "}
      <a className={link} href="/llms.txt">
        llms.txt
      </a>
      , and a Markdown version of every page at its address plus <Code>index.md</Code>.
    </Text>
  </>
);

const NotFound = () => (
  <>
    <Title>Page not found</Title>
    <Lead>
      Try{" "}
      <a className={link} href="/">
        the list of countries and regions
      </a>
      .
    </Lead>
  </>
);

const PAGES = { Home, Ranking, Faq, Developers, NotFound };

/** A page's `<body>` contents: the named page inside the site's header and footer. */
export function render(page, site, props) {
  const Page = PAGES[page];
  return renderToStaticMarkup(
    <Layout {...site}>
      <Page {...props} />
    </Layout>,
  );
}
