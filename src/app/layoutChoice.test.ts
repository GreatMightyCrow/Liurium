import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import {
  columns,
  onNotes,
  useColumn,
  useLayoutChoice,
  useSidebarCollapsed,
} from "./layoutChoice";

afterEach(() => {
  window.localStorage.clear();
  vi.restoreAllMocks();
});

test("a choice starts at its default and is remembered", () => {
  const first = renderHook(() => useLayoutChoice("liurium.test", false));
  expect(first.result.current[0]).toBe(false);
  act(() => {
    first.result.current[1](true);
  });
  expect(first.result.current[0]).toBe(true);

  const again = renderHook(() => useLayoutChoice("liurium.test", false));
  expect(again.result.current[0]).toBe(true);
});

test("without storage the default applies and choices still work", () => {
  vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  const { result } = renderHook(() => useLayoutChoice("liurium.test", true));
  expect(result.current[0]).toBe(true);
  act(() => {
    result.current[1](false);
  });
  expect(result.current[0]).toBe(false);
});

test("the sidebar starts collapsed on Notes only", () => {
  expect(onNotes("/notes")).toBe(true);
  expect(onNotes("/notes/Ideas/Plan.md")).toBe(true);
  expect(onNotes("/notes-old")).toBe(false);
  expect(
    renderHook(() => useSidebarCollapsed("/notes/a.md")).result.current[0],
  ).toBe(true);
  expect(
    renderHook(() => useSidebarCollapsed("/projects")).result.current[0],
  ).toBe(false);
});

test("a stored width is only used within the column's limits", () => {
  const stored = (value: string) => {
    window.localStorage.setItem("liurium.width.sidebar", value);
    return renderHook(() => useColumn("sidebar")).result.current;
  };
  expect(stored("300")[0].width).toBe(300);
  expect(stored("300")[1].style).toEqual({ "--width-sidebar": "300px" });
  expect(stored("5")[0].width).toBe(columns.sidebar.least);
  expect(stored("99999")[0].width).toBe(columns.sidebar.most);
  expect(stored("wide")[0].width).toBe(columns.sidebar.normal);
  expect(stored("wide")[1].style).toBeUndefined();
});
