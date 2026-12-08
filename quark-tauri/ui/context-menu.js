(function (global) {
  function submenuSide(anchorLeft, anchorWidth, menuWidth, viewportWidth) {
    return anchorLeft + anchorWidth + menuWidth + 8 <= viewportWidth ? "right" : "left";
  }
  global.QuarkContextMenu = { submenuSide };
})(globalThis);
