function focusable(element: HTMLElement) {
  if (element.tabIndex < 0 || element.hasAttribute("disabled")) {
    return false;
  }

  switch (element.tagName) {
    case "A":
      return (
        !!(element as HTMLAnchorElement).href &&
        (element as HTMLAnchorElement).rel !== "ignore"
      );
    case "INPUT":
      return (element as HTMLInputElement).type !== "hidden";
    case "BUTTON":
    case "SELECT":
    case "TEXTAREA":
    // Without it nobody could open a closed `details` with the keyboard.
    case "SUMMARY":
      return true;
    default:
      return false;
  }
}

class FocusTrap {
  private container: HTMLElement;
  private restoreFocusElement: HTMLElement;
  private nodeWalker: TreeWalker;

  constructor(container: HTMLElement) {
    this.container = container;
    this.restoreFocusElement = document.activeElement as HTMLElement;
    this.nodeWalker = document.createTreeWalker(
      this.container,
      NodeFilter.SHOW_ELEMENT,
      {
        acceptNode: (node) => {
          if (node instanceof HTMLElement && focusable(node)) {
            return NodeFilter.FILTER_ACCEPT;
          }
          return NodeFilter.FILTER_SKIP;
        },
      }
    );
    this.focusNext();
    this.container.addEventListener("keydown", (event) => {
      // An editor inside may have used the key, for example to indent.
      if (event.key === "Tab" && !event.defaultPrevented) {
        // The focus may have moved by pointer or by script since the last Tab.
        const focused = document.activeElement;
        if (focused && this.container.contains(focused)) {
          this.nodeWalker.currentNode = focused;
        }
        if (event.shiftKey) {
          this.focusPrevious();
        } else {
          this.focusNext();
        }
        event.preventDefault();
      }
    });
  }

  remove() {
    this.restoreFocusElement.focus();
  }

  focusNext() {
    this.move(
      () => this.nodeWalker.nextNode(),
      () => this.nodeWalker.nextNode()
    );
  }

  focusPrevious() {
    this.move(
      () => this.nodeWalker.previousNode(),
      () => this.nodeWalker.lastChild()
    );
  }

  // Goes on until an element takes the focus. One in a closed `details` or in a disabled
  // `fieldset` does not. At the end it starts over once, from the other end of the container.
  private move(step: () => Node | null, restart: () => Node | null) {
    const before = document.activeElement;
    let restarted = false;
    let node = step();
    while (node || !restarted) {
      if (node) {
        (node as HTMLElement).focus();
        // An element may also pass the focus on.
        const focused = document.activeElement;
        if (focused === node || focused !== before) return;
        node = step();
      } else {
        restarted = true;
        this.nodeWalker.currentNode = this.container;
        node = restart();
      }
    }
  }
}

declare global {
  interface Window {
    createFocusTrap: (container: HTMLElement) => FocusTrap;
  }
}

window.createFocusTrap = (container: HTMLElement) => {
  return new FocusTrap(container);
};

export {};
