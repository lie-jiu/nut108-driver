import type { ReactNode } from "react";

import { PaneRail, type Page } from "./Shell";

interface Props {
  page: Page;
  onPage: (page: Page) => void;
  /** 上半屏的键盘画布；宏/配置页不传，面板占满。 */
  stage?: ReactNode;
  /** 分类栏（VIA SubmenuCell）。 */
  submenu?: ReactNode;
  children: ReactNode;
}

/**
 * VIA Configure 的三段式布局：
 *   画布区（键盘） / 底部面板（图标栏 + 分类栏 + 内容）。
 */
export function PaneShell({ page, onPage, stage, submenu, children }: Props) {
  const hasStage = stage !== undefined;
  return (
    <div className={hasStage ? "page has-stage" : "page no-stage"}>
      {hasStage ? <div className="stage-zone">{stage}</div> : null}
      <div className={submenu ? "pane-zone" : "pane-zone no-submenu"}>
        <PaneRail page={page} onPage={onPage} />
        {submenu ? <div className="pane-submenu">{submenu}</div> : null}
        <div className="pane-content">{children}</div>
      </div>
    </div>
  );
}
