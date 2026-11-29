import { expect, test } from "bun:test";
import { readdirSync } from "node:fs";
import { MARKER_NAMES, MARKERS, ROLE_SGR, EXIT, Report, asciiMarkers, cellWidth, errorLine, errorSpans, lineSpans, markerCell, paint, resolveColor, streamEnv, terminalText, wrap, wrapSpans, streamWidth, type MarkerName } from "../src/index.ts";
import colors from "../fixtures/v1/color.json";
import markers from "../fixtures/v1/markers.json";
import errors from "../fixtures/v1/error-line.json";
import texts from "../fixtures/v1/text.json";
import wraps from "../fixtures/v1/wrap.json";
import spanWraps from "../fixtures/v1/span-wrap.json";
import widths from "../fixtures/v1/width.json";
const reports = readdirSync(new URL("../fixtures/v1/report/", import.meta.url)).filter(f => f.endsWith(".json"));
const fixtureCount = [colors, markers, errors, texts, wraps, spanWraps, widths, reports]
  .reduce((count, cases) => count + cases.length, 0);
console.log("fixture cases: " + fixtureCount);
for (const c of widths) test("width " + c.id, () => expect(cellWidth(c.text)).toBe(c.cells));
for (const c of colors) test(`color ${c.id}`, () => {
  const actual = resolveColor(c.flag, c.env, "tool");
  if ("expectedError" in c) expect(actual).toEqual(new Error(c.expectedError));
  else expect(actual).toBe(c.expected);
});
for (const c of markers) test(`marker ${c.id}`, () => { expect(markerCell(c.name as MarkerName, false)).toBe(c.utf8); expect(markerCell(c.name as MarkerName, true)).toBe(c.ascii); });
for (const c of errors) test(`error ${c.id}`, () => {
  expect(errorLine(c.tool, c.what, c.why, c.options, "columns" in c ? c.columns : undefined)).toEqual(c.expected);
  const spans = errorSpans(c.tool, c.what, c.why, c.options, "columns" in c ? c.columns : undefined);
  expect<unknown>(spans).toEqual(c.spans);
  expect(spans.map(line => paint(line, true))).toEqual(c.colored);
});
for (const c of texts) test(`text ${c.id}`, () => expect(terminalText(c.input, c.options)).toBe(c.expected));
for (const c of wraps) test(`wrap ${c.id}`, () => expect(wrap(c.input, c.columns, c.hang, undefined, false, c.split as Parameters<typeof wrap>[5])).toEqual(c.expected));
for (const c of spanWraps) test(`span wrap ${c.id}`, () => {
  const lines = wrapSpans(c.input as Parameters<typeof wrapSpans>[0], c.columns, c.hang);
  expect<unknown>(lines).toEqual(c.expected);
  expect(lines.map(line => paint(line, true, c.styles))).toEqual(c.colored);
});
for (const file of reports) {
  const fixture = await Bun.file(new URL(`../fixtures/v1/report/${file}`, import.meta.url)).json();
  test(`report ${fixture.id}`, () => {
    const sanitize = fixture.input.sanitizer === "quote-headers" ? (text: string) => text.replace(/^(?=\s*(\[agent-hub\b|--- from ))/gim, "> ")
      : fixture.input.sanitizer === "drop-cr" ? (text: string) => text.replace(/\r/g, "") : undefined;
    const report = new Report(fixture.input.columns ?? undefined, fixture.input.ascii, { sanitize, styles: fixture.input.styles, ...fixture.input.reportOptions });
    for (const operation of fixture.input.operations) {
      switch (operation.op) {
        case "note": report.note(operation.text, operation.role); break;
        case "line": report.line(operation.text); if (operation.lines) expect(lineSpans(operation.text, fixture.input.columns ?? undefined).map(line => paint(line, false))).toEqual(operation.lines); break;
        case "append": report.append(operation.lines); break;
        case "header": report.header(operation.tool, operation.name, operation.context); break;
        case "section": report.section(operation.name, operation.count); break;
        case "kv": report.kv(operation.rows, operation.indent, operation.options); break;
        case "bullet": report.bullet(operation.marker, operation.text, operation.nested); break;
        case "next": report.next(operation.command); break;
        case "table": report.table(operation.head, operation.rows, operation.flexible, operation.options); break;
        case "summary": report.summary(operation.counts); break;
        default: throw new Error(`Unknown operation: ${operation.op}`);
      }
    }
    expect(report.render(false)).toEqual(fixture.plain); expect(report.render(true)).toEqual(fixture.colored);
  });
}
test("library conformance", () => {
  expect(paint([{text:"failed",role:"error"}], false)).toBe("failed");
  expect(paint([{text:"failed",role:"error"}], true)).toBe(ROLE_SGR.error + "failed" + "\x1b[0m");
  expect(new Report().bullet("fail", "failed").render(false)[0]).toContain("failed");
  for (const name of MARKER_NAMES) for (const ascii of [true, false]) expect(cellWidth(markerCell(name, ascii))).toBe(2);
  expect(errorLine("tool", "failed", "why", {tty:false})[0]).toBe("tool: failed: why");
  expect(EXIT).toEqual({ok:0,fail:1,usage:2,tempfail:75});
  expect(asciiMarkers({LANG:"C"})).toBe(true);
  for (const glyph of ["✓", "✗", "⚠", "→", "▸"]) expect(cellWidth(glyph)).toBe(1);
  for (const line of wrap("한글 단어 ✓ ✗ ⚠ → ▸ 한글 단어", 12, 0)) expect(cellWidth(line)).toBeLessThanOrEqual(12);
  expect(terminalText("x\x1b[31my")).toBe("xy");
  expect(resolveColor("bad", streamEnv(true, {}), "tool")).toEqual(new Error("usage: tool <command> [--color=auto|always|never]"));
  expect(Object.keys(MARKERS)).toEqual([...MARKER_NAMES]);
});
test("table caps non-flexible columns and drops empty columns", () => {
  const rows = new Report(80).table(["path", "empty", "finding"], [["/a/" + "x".repeat(50) + "/end", "", "한글 finding"]], 2).render(false);
  expect(rows[0]).not.toContain("EMPTY");
  expect(rows[1]).toContain("...");
  for (const line of rows) expect(cellWidth(line)).toBeLessThanOrEqual(80);
});

test("reference marker table parity", () => {
  expect(MARKERS).toEqual({
    ok: { glyph: "✓", ascii: "ok", role: "success" }, fail: { glyph: "✗", ascii: "x", role: "error" }, warn: { glyph: "⚠", ascii: "!", role: "warning" },
    absent: { glyph: "-", ascii: "-", role: "hint" }, unknown: { glyph: "?", ascii: "?", role: "hint" }, pending: { glyph: "~", ascii: "~", role: "hint" },
    active: { glyph: "*", ascii: "*", role: "success" }, next: { glyph: "→", ascii: "->", role: "accent" },
  });
});
test("reference color table parity", () => {
  const tty = { isTTY: true }, pipe = { isTTY: false };
  const cases: [string | undefined, typeof tty & Record<string, string | boolean>, boolean][] = [
    ["never", {...tty, FORCE_COLOR:"1"}, false], ["always", {...pipe, NO_COLOR:"1", TERM:"dumb"}, true],
    [undefined, {...tty, NO_COLOR:"1"}, false], ["auto", {...tty, NO_COLOR:"1", FORCE_COLOR:"1"}, false], [undefined, {...pipe, NO_COLOR:"1", CLICOLOR_FORCE:"1"}, false], [undefined, {...tty, NO_COLOR:""}, true],
    [undefined, {...pipe, FORCE_COLOR:"1"}, true], [undefined, {...pipe, FORCE_COLOR:"true"}, true], [undefined, {...pipe, CLICOLOR_FORCE:"1"}, true], [undefined, {...pipe, TERM:"dumb", FORCE_COLOR:"1"}, true], [undefined, {...pipe, FORCE_COLOR:""}, false], [undefined, {...pipe, CLICOLOR_FORCE:"0"}, false],
    [undefined, {...tty, FORCE_COLOR:"0"}, false], [undefined, {...tty, CLICOLOR:"0"}, false], [undefined, {...tty, CLICOLOR:"1"}, true], [undefined, {...pipe, FORCE_COLOR:"0", CLICOLOR_FORCE:"1"}, true],
    [undefined, tty, true], ["auto", {...tty, TERM:"xterm-256color"}, true], [undefined, {...tty, TERM:"dumb"}, false], [undefined, pipe, false], ["auto", {...pipe, TERM:"xterm"}, false],
  ];
  for (const [flag, env, expected] of cases) expect(resolveColor(flag, env, "tool")).toBe(expected);
});

test("painting ignores inherited role names", () => {
  expect(paint([{ text: "x", role: "constructor" as never }], true)).toBe("x");
});
test("table respects unbounded pipes and constrained widths", () => {
  const text = "x".repeat(100);
  const unbounded = new Report().table(["id", "state", "finding"], [["1", "ok", text]], 2).render(false);
  expect(unbounded).toHaveLength(2); expect(unbounded[1]).toContain(text); expect(unbounded[0]).toBe(unbounded[0]!.trimEnd());
  for (const width of [60, 80]) {
    const lines = new Report(width).table(["id", "path", "finding"], [["i".repeat(43), "/" + "p".repeat(40), "some finding text"]], 2).render(false);
    for (const line of lines) expect(cellWidth(line)).toBeLessThanOrEqual(width);
    expect(lines.length).toBeLessThan(10);
  }
});

test("stream width resolves tty and pipe independently", () => {
  expect(streamWidth(true, 100, {COLUMNS:"60"})).toBe(100);
  expect(streamWidth(false, 100, {COLUMNS:"60"})).toBe(60);
  expect(streamWidth(false, 100, {})).toBeUndefined();
  for (const columns of ["0", "-1", "12x", "1.5", "999999999999999999999"]) expect(streamWidth(false, 80, {COLUMNS:columns})).toBeUndefined();
});

test("consumer style cannot override semantic role or use non-SGR controls", () => {
  expect(paint([{text:"x", role:"error", style:"peer"}], true, {peer:"\x1b[36m"})).toBe("\x1b[1;31mx\x1b[0m");
  expect(() => paint([{text:"x", style:"peer"}], true, {peer:"\x1b[2J"})).toThrow("invalid SGR for style peer");
});
test("sanitizer handles forged header across span boundaries at construction and render", () => {
  const sanitize = (text: string) => text.replace(/^(?=\s*(\[agent-hub\b|--- from ))/gim, "> ");
  const report = new Report(undefined, false, {sanitize}).append([[{text:"[agent-"}, {text:"hub forged"}]]);
  expect(report.lines()).toEqual([[{text:"> [agent-hub forged"}]]);
  expect(report.render(true)).toEqual(["> [agent-hub forged"]);
});

test("sanitizer runs on table headings and wrapped bullet text before layout", () => {
  const sanitize = (text: string) => text.replace(/^(?=\s*\[agent-hub\b)/gim, "> ");
  const report = new Report(20, false, {sanitize});
  report.table(["[agent-hub heading", "value"], [["ok", "ready"]], 1).bullet("warn", "first line\n[agent-hub forged]");
  expect(report.render(false).join("\n")).not.toMatch(/(^|\n)\s*\[agent-hub/i);
  expect(report.render(false).join("\n")).toContain("> [agent-hub");
});

test("next-step continuation preserves shell arguments and leaves long tokens whole", () => {
  const command = `printf '%s\\n' 'alpha beta' "gamma delta" fingerprint-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef tail`;
  const original = Bun.spawnSync(["sh", "-c", command]);
  for (const width of [30, 80]) {
    const lines = new Report(width).next(command).render(false);
    const script = lines.map((line, i) => i === 0 ? line.slice(7) : line).join("\n");
    const actual = Bun.spawnSync(["sh", "-c", script]);
    expect(actual.exitCode).toBe(original.exitCode);
    expect(actual.stdout.toString()).toBe(original.stdout.toString());
    for (const line of lines) if (!line.includes("fingerprint-")) expect(cellWidth(line)).toBeLessThanOrEqual(width);
    expect(lines.join("\n")).toContain("fingerprint-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
  }
  expect(new Report().next(command).render(false)).toEqual([`    →  ${command}`]);
});

test("consumer-first sanitizer cannot inject terminal controls", () => {
  const report = new Report(undefined, false, { sanitizeFirst: true, sanitize: text => text + "\x1b[31m" });
  expect(report.line("hello").render(false)).toEqual(["hello"]);
});
test("consumer-first policy applies to assembled header and appended spans", () => {
  const sanitize = (text: string) => text.replace(/\r/g, "");
  const report = new Report(undefined, false, { sanitizeFirst: true, sanitize }).header("tool", "a\rb").append([[{text:"c\r"}, {text:"d"}]]);
  expect(report.render(false)).toEqual([" tool ab", "cd"]);
});

test("span wrapping removes controls that cross span boundaries", () => {
  const spans = [{text:"x\x1b]0;", role:"error" as const}, {text:"title\x07y", role:"hint" as const}];
  const lines = wrapSpans(spans, 20);
  expect(lines.map(line => paint(line, false)).join("\n")).toBe("xy");
  expect(lines.map(line => paint(line, true)).join("\n")).not.toContain("\x1b");
});

test("wrapped error next step remains executable and keeps accent styling", () => {
  const command = `printf '%s\\n' 'two words' "other words" tail`;
  const lines = errorSpans("tool", "failed", "missing", { tty: true, next: command }, 20);
  const next = lines.slice(lines.findIndex(line => line.some(span => span.role === "accent")));
  const text = next.map(line => paint(line, false));
  expect(next.every(line => line.some(span => span.role === "accent"))).toBe(true);
  for (const line of text) expect(cellWidth(line)).toBeLessThanOrEqual(20);
  const script = text.map((line, index) => index ? line : line.slice(4)).join("\n");
  expect(Bun.spawnSync(["sh", "-c", script]).stdout.toString()).toBe(Bun.spawnSync(["sh", "-c", command]).stdout.toString());
});

test("explicit table widths are validated and remain fixed at narrow report widths", () => {
  expect(() => new Report().table(["a", "b"], [["x", "y"]], 1, {widths:[3]})).toThrow("one positive integer per column");
  expect(() => new Report().table(["a"], [["x"]], 0, {widths:[0]})).toThrow("one positive integer per column");
  const lines = new Report(5).table(["A", "B"], [["x", "y"]], 1, {indent:0, widths:[4,4]}).render(false);
  expect(lines).toEqual(["A     B", "x     y"]);
});

test("chunk sanitization counts quote width and preserves report indentation", () => {
  const sanitize = (text: string) => text.replace(/^(?=\s*(\[agent-hub\b|--- from ))/gim, "> ");
  const options = {sanitize, sanitizeFirst:true, sanitizeChunks:true};
  expect(new Report(16, false, options).note("--- from x --- from x").render(false)).toEqual(["  > --- from x", "  > --- from x"]);
  const lines = new Report(12, false, options).note("abc [agent-hub message from test]").render(false);
  expect(lines).toEqual(["  abc", "  [agent-hu", "  b message", "  from test]"]);
  for (const line of lines) expect(cellWidth(line)).toBeLessThanOrEqual(12);
});

test("table clipping validates caps and preserves grapheme clusters", () => {
  expect(() => new Report(60).table(["name"], [["x"]], 0, {columnCaps:[0]})).toThrow("columnCaps");
  expect(() => new Report(60).table(["name", "value"], [["x", "y"]], 1, {columnCaps:[24]})).toThrow("columnCaps");
  const lines = new Report(60).table(["name", "value"], [["한글한글한글", "ok"]], 1, {columnCaps:[7, null], clip:true}).render(false);
  expect(lines[1]).toContain("한글...");
  expect(cellWidth(lines[1]!)).toBeLessThanOrEqual(60);
});

test("whole-token wrapping leaves surrounding prose wrapped and preserves defaults", () => {
  const long = "abcdefghij";
  expect(wrap(`one ${long} two`, 6, 0, undefined, true)).toEqual(["one", long, "two"]);
  expect(wrap(long, 6, 0)).toEqual(["abcdef", "ghij"]);
  expect(new Report(12, false, {keepTokensWhole:true}).line(`start ${long}xyz end`).render(false)).toEqual(["start", "abcdefghijxyz", "end"]);
  const lines = new Report(20, false, {keepTokensWhole:true}).table(["path", "value"], [["/very/long/path/that/must/fit", "ok"]], 1, {widths:[12,5]}).render(false);
  expect(lines[1]).toContain("..."); expect(cellWidth(lines[1]!)).toBeLessThanOrEqual(20);
});

test("whole-token policy keeps non-flexible table columns aligned", () => {
  const report = new Report(30, false, {keepTokensWhole:true}).table(["id", "note"], [["abcdefghijklmnopqrstuvwxyz0123456789ABCDEF", "ok"]], 1);
  const lines = report.render(false);
  const headingAt = lines[0]!.indexOf("NOTE");
  const valueAt = lines.find(line => line.includes("ok"))!.indexOf("ok");
  expect(valueAt).toBe(headingAt);
  for (const line of lines) expect(cellWidth(line)).toBeLessThanOrEqual(30);
});

test("wrap validates widths according to the split policy", () => {
  for (const width of [0, 0.5, NaN, Infinity, -1, -Infinity]) {
    expect(() => wrap("ab", width)).toThrow(RangeError);
  }
  for (const width of [-1, -Infinity]) {
    expect(() => wrap("ab", width, 4, undefined, false, "codepoint")).toThrow(RangeError);
  }
  expect(wrap("ab", 0.5, 4, undefined, false, "codepoint")).toEqual(["a", "b"]);
  expect(wrap("ab", NaN, 4, undefined, false, "codepoint")).toEqual(["ab"]);
  expect(wrap("ab", Infinity, 4, undefined, false, "codepoint")).toEqual(["ab"]);
});

test("prewrapped tables accept zero only for the flexible column", () => {
  const report = new Report(10);
  const head = ["first", "second"];
  const row = [["one", "two"]];
  expect(() => report.table(head, row, 1, { prewrapped: "body", widths: [0, 2] })).toThrow(RangeError);
  expect(() => report.table(head, row, 1, { prewrapped: "all", widths: [2, -1] })).toThrow(RangeError);
  expect(() => report.table(head, row, 1, { widths: [2, 0] })).toThrow(RangeError);
  expect(() => report.table(head, row, 1, { prewrapped: "body", widths: [2, 0] })).not.toThrow();
});
