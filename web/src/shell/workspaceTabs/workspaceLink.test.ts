import { describe, expect, it } from "vitest";

import { formatWorkspaceLink, parseWorkspaceLink } from "./workspaceLink";
import type { WorkspaceLink } from "./workspacePlace";

function parsed(text: string): WorkspaceLink {
  const result = parseWorkspaceLink(text);
  if (!result.ok) throw new Error(`expected ${text} to parse: ${result.reason}`);
  return result.link;
}

function refusal(text: string): string {
  const result = parseWorkspaceLink(text);
  if (result.ok) throw new Error(`expected ${text} to be refused`);
  return result.reason;
}

const PR = "https://github.com/o/r/pull/12";

describe("parseWorkspaceLink / formatWorkspaceLink", () => {
  const canonical: [string, WorkspaceLink][] = [
    ["pantheon://new", { place: { kind: "new" } }],
    ["pantheon://new?app=terminal", { place: { kind: "new", app: "terminal" } }],
    ["pantheon://files", { place: { kind: "files" } }],
    [
      "pantheon://files?path=src/a.ts&line=12-20&column=4&comment=c1",
      {
        place: {
          kind: "files",
          path: "src/a.ts",
          line: { start: 12, end: 20, column: 4 },
          comment: "c1",
        },
      },
    ],
    ["pantheon://files?path=/etc/hosts", { place: { kind: "files", path: "/etc/hosts" } }],
    ["pantheon://changes", { place: { kind: "changes" } }],
    [
      "pantheon://changes?path=a.go&line=40&base=main&head=HEAD",
      {
        place: {
          kind: "changes",
          path: "a.go",
          line: { start: 40 },
          range: { base: "main", head: "HEAD" },
        },
      },
    ],
    ["pantheon://changes?base=main", { place: { kind: "changes", range: { base: "main" } } }],
    [
      "pantheon://changes?path=a.go&base=main&file-tab=1",
      { place: { kind: "changes", path: "a.go", range: { base: "main" }, fileTab: true } },
    ],
    [
      "pantheon://changes?path=a.go&compare=branch-point",
      {
        place: {
          kind: "changes",
          path: "a.go",
          comparison: { kind: "saved", intent: "branch-point" },
        },
      },
    ],
    [
      "pantheon://changes?compare-base=v1.2&compare-head=feature",
      { place: { kind: "changes", comparison: { kind: "typed", base: "v1.2", head: "feature" } } },
    ],
    [
      "pantheon://changes?compare-base=main",
      { place: { kind: "changes", comparison: { kind: "typed", base: "main", head: "" } } },
    ],
    [
      "pantheon://changes?compare=head&compare-root=/repo/.worktrees/feature",
      {
        place: {
          kind: "changes",
          comparison: { kind: "saved", intent: "head" },
          comparisonRoot: "/repo/.worktrees/feature",
        },
      },
    ],
    ["pantheon://pulls", { place: { kind: "pulls" } }],
    [
      `pantheon://pull?url=${encodeURIComponent(PR)}`,
      { place: { kind: "pull", url: PR, view: "summary" } },
    ],
    [
      `pantheon://pull?url=${encodeURIComponent(PR)}&view=changes&commit=abc1234&path=a.ts&line=3`,
      {
        place: {
          kind: "pull",
          url: PR,
          view: "changes",
          commit: "abc1234",
          path: "a.ts",
          line: { start: 3 },
        },
      },
    ],
    [
      `pantheon://pull?url=${encodeURIComponent(PR)}&view=changes&list=1`,
      { place: { kind: "pull", url: PR, view: "changes", list: true } },
    ],
    [
      `pantheon://pull?url=${encodeURIComponent(PR)}&focus=checks`,
      { place: { kind: "pull", url: PR, view: "summary", focus: "checks" } },
    ],
    ["pantheon://terminal/term%3A1", { place: { kind: "terminal", key: "term:1" } }],
    ["pantheon://agents", { place: { kind: "agents" } }],
    ["pantheon://tasks", { place: { kind: "tasks" } }],
    ["pantheon://agent/child-1", { place: { kind: "agent", id: "child-1" } }],
    ["pantheon://chat", { place: { kind: "chat" } }],
    ["pantheon://chat/conv-9", { place: { kind: "chat", id: "conv-9" } }],
    ["pantheon://search", { place: { kind: "search" } }],
    ["pantheon://search?q=hello%20world", { place: { kind: "search", query: "hello world" } }],
    ["pantheon://web", { place: { kind: "web" } }],
    ["https://example.com/a?b=1", { place: { kind: "web", url: "https://example.com/a?b=1" } }],
    [
      "pantheon://files?path=a.ts&session=s1&tab=t2",
      { place: { kind: "files", path: "a.ts" }, session: "s1", tab: "t2" },
    ],
    [
      `pantheon://web?url=${encodeURIComponent("https://example.com/?session=page")}&session=s1`,
      { place: { kind: "web", url: "https://example.com/?session=page" }, session: "s1" },
    ],
  ];

  it.each(canonical)("parses %s and formats it back", (text, link) => {
    expect(parsed(text)).toEqual(link);
    expect(formatWorkspaceLink(link)).toBe(text);
  });

  it("round-trips the largest safe line", () => {
    const text = "pantheon://files?path=a.ts&line=1-9007199254740991";
    expect(formatWorkspaceLink(parsed(text))).toBe(text);
  });

  it("round-trips paths with spaces, plus signs and unicode", () => {
    const link: WorkspaceLink = { place: { kind: "files", path: "docs/a b+c/ß.md" } };
    expect(parsed(formatWorkspaceLink(link))).toEqual(link);
  });

  it("canonicalizes paths, defaults and parameter order", () => {
    expect(parsed("pantheon://files?path=./src/../lib//b.ts/")).toEqual({
      place: { kind: "files", path: "lib/b.ts" },
    });
    expect(
      formatWorkspaceLink(parsed(`pantheon://pull?view=summary&url=${encodeURIComponent(PR)}`)),
    ).toBe(`pantheon://pull?url=${encodeURIComponent(PR)}`);
    expect(parsed("pantheon://files?path=a.ts&line=5-5")).toEqual({
      place: { kind: "files", path: "a.ts", line: { start: 5 } },
    });
    expect(
      parsed("pantheon://changes?compare=head&compare-root=/repo/./x/../.worktrees/feature/"),
    ).toEqual({
      place: {
        kind: "changes",
        comparison: { kind: "saved", intent: "head" },
        comparisonRoot: "/repo/.worktrees/feature",
      },
    });
    expect(parsed("PANTHEON://Files")).toEqual({ place: { kind: "files" } });
    expect(parsed("pantheon://files#ignored")).toEqual({ place: { kind: "files" } });
  });

  it.each(["0", "true", "", "11"])(
    "leaves a pull request out of list mode for list=%j",
    (value) => {
      expect(parsed(`pantheon://pull?url=${encodeURIComponent(PR)}&list=${value}`)).toEqual({
        place: { kind: "pull", url: PR, view: "summary" },
      });
    },
  );

  it("drops and reports parameters a kind doesn't take", () => {
    const result = parseWorkspaceLink("pantheon://pulls?path=a.ts&zoom=2&tab=t1");
    expect(result).toEqual({
      ok: true,
      link: { place: { kind: "pulls" }, tab: "t1" },
      ignored: ["path", "zoom"],
    });
  });

  it("keeps a page's own session parameter out of the envelope", () => {
    expect(parsed("https://example.com/?session=page&tab=x")).toEqual({
      place: { kind: "web", url: "https://example.com/?session=page&tab=x" },
    });
  });

  it.each([
    ["pantheon://files?path=a.ts&line=5-2", "ends before it starts"],
    ["pantheon://files?path=a.ts&line=0", "isn't a valid line"],
    ["pantheon://files?path=a.ts&line=9007199254740992", "isn't a valid line"],
    [`pantheon://files?path=a.ts&line=${"9".repeat(400)}`, "isn't a valid line"],
    ["pantheon://files?path=a.ts&line=Infinity", "isn't a valid line"],
    ["pantheon://files?path=a.ts&line=1e3", "isn't a valid line"],
    ["pantheon://files?path=a.ts&line=3&column=9007199254740992", "isn't a valid column"],
    ["pantheon://files?path=a.ts&column=3", "A column needs a line"],
    ["pantheon://files?path=../secret", "goes above its folder"],
    ["pantheon://files?path=/../etc", "goes above its folder"],
    ["pantheon://files?path=.", "Name a file or folder"],
    ["pantheon://files?path=a%00b", "NUL"],
    ["pantheon://pull", "needs its url"],
    ["pantheon://pull?url=http%3A%2F%2Fgithub.com%2Fo%2Fr%2Fpull%2F1", "must use https"],
    [`pantheon://pull?url=${encodeURIComponent(PR)}&view=checks`, "no view"],
    [`pantheon://pull?url=${encodeURIComponent(PR)}&commit=xyz`, "isn't a commit SHA"],
    ["pantheon://changes?head=HEAD", "needs a base"],
    ["pantheon://changes?compare-head=HEAD", "needs a base"],
    ["pantheon://changes?compare=sideways", "can't compare with “sideways”"],
    ["pantheon://changes?compare=head&compare-base=main", "not both"],
    ["pantheon://changes?compare-root=/repo/wt", "needs a comparison too"],
    ["pantheon://changes?compare=head&compare-root=wt", "must be an absolute path"],
    ["pantheon://changes?compare=head&compare-root=/repo%00/wt", "NUL character"],
    ["pantheon://terminal", "needs an ID"],
    ["pantheon://agent", "needs an ID"],
    ["pantheon://files/abc", "doesn't take an ID"],
    ["pantheon://new?app=files", "no app"],
    ["pantheon://web?url=file%3A%2F%2F%2Fetc%2Fpasswd", "Only http and https"],
    ["pantheon://teleport", "no workspace place"],
    ["pantheon://agent/a/b", "at most one ID"],
    ["pantheon://terminal/%E0%A4%A", "percent-encoding"],
    ["ftp://example.com", "isn't a workspace link"],
    ["javascript:alert(1)", "isn't a workspace link"],
  ])("refuses %s", (text, reason) => {
    expect(refusal(text)).toContain(reason);
  });
});
