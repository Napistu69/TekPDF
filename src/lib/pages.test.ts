import { describe, expect, it } from "vitest";
import { describePages, everyN, formatBytes, isIdentity, moveItem, parseGroups, parsePageList } from "./pages";

describe("page lists (same rules as pages::parse_groups in Rust)", () => {
  it("parses ranges the way people write them", () => {
    expect(parsePageList("1-3, 5", 10)).toEqual([0, 1, 2, 4]);
    expect(parsePageList("9-", 10)).toEqual([8, 9]);
    expect(parsePageList("-2", 10)).toEqual([0, 1]);
    expect(parsePageList("3-1", 10)).toEqual([2, 1, 0]);
    expect(parsePageList("2,2,end", 4)).toEqual([1, 3]);
    expect(parseGroups("1-2;3", 3)).toEqual([[0, 1], [2]]);
  });
  it("refuses pages that do not exist, with a plain message", () => {
    expect(() => parsePageList("0", 3)).toThrow(/outside pages 1 to 3/);
    expect(() => parsePageList("4", 3)).toThrow(/outside pages 1 to 3/);
    expect(() => parsePageList("abc", 3)).toThrow(/not a page range/);
    expect(() => parsePageList(" ", 3)).toThrow(/at least one page/);
  });
  it("splits every N pages", () => {
    expect(everyN(5, 2)).toEqual([[0, 1], [2, 3], [4]]);
    expect(() => everyN(5, 0)).toThrow();
  });
  it("works out the new order after a drag", () => {
    expect(moveItem(4, 0, 2)).toEqual([1, 2, 0, 3]);
    expect(moveItem(4, 3, 0)).toEqual([3, 0, 1, 2]);
    expect(isIdentity(moveItem(4, 1, 1))).toBe(true);
    expect([...moveItem(5, 4, 1)].sort()).toEqual([0, 1, 2, 3, 4]);
  });
  it("describes pages and sizes for messages", () => {
    expect(describePages([4, 0, 1, 2, 2])).toBe("1-3, 5");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
  });
});
