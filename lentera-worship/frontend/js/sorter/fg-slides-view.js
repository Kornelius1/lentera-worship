import { $ } from "../core/utils.js";
import { initViewMenu } from "../ui/view-menu.js";

export function initSorterNav(grid, showSlide) {
  initViewMenu({
    btn: $("view-btn"),
    menu: $("view-menu"),
    grid,
    key: "view.fg",
    cssVar: "--thumb",
    sizes: { xl: 380, large: 280, medium: 200, small: 120 },
  });
}