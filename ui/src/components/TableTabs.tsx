// Contextual ribbon tabs for tables: 表格設計 (style, shading, borders) and 版面配置 (rows, merge, alignment).
import { t } from "../i18n";
import { useMemo, useState, type ReactNode } from "react";
import { icons } from "./icons";
import { ColorPicker } from "./ColorPicker";
import { Popover } from "./Popover";
import type { Command, TableFlagsInfo, TableStyleInfo } from "../lib/commands";
import type { Status } from "../lib/status";

const keepFocus = (e: React.MouseEvent) => e.preventDefault();

function Button(props: { icon: ReactNode; label: string; onClick: () => void; disabled?: boolean; large?: boolean; active?: boolean }) {
  const cls = ["rb-btn", props.large && "large", props.active && "active"].filter(Boolean).join(" ");
  return (
    <button className={cls} onClick={props.onClick} disabled={props.disabled} title={props.label} aria-pressed={props.active} onMouseDown={keepFocus}>
      {props.icon}
      <span>{props.label}</span>
    </button>
  );
}

function Group({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="rb-group" role="group" aria-label={label}>
      <div className="rb-items">{children}</div>
    </div>
  );
}

const FLAGS: [string, string][] = [
  ["firstRow", t("table.headerRow")],
  ["firstCol", t("table.firstColumn")],
  ["lastRow", t("table.totalRow")],
  ["lastCol", t("table.lastColumn")],
  ["bandRow", t("table.bandedRows")],
  ["bandCol", t("table.bandedColumns")],
];

const BORDERS: [string, string][] = [
  ["all", t("table.allBorders")],
  ["outside", t("table.outsideBorders")],
  ["inside", t("table.insideBorders")],
  ["top", t("table.topBorder")],
  ["bottom", t("table.bottomBorder")],
  ["left", t("table.leftBorder")],
  ["right", t("table.rightBorder")],
  ["none", t("table.noBorder")],
];

const STYLE_KEY = { Light: "table.styleLight", Medium: "table.styleMedium", Dark: "table.styleDark", Themed: "table.styleThemed" } as const;

/** 樣式在介面上的名稱：檔案裡的英文名稱（"Light Style 1 - Accent 2"）換成目前語言。 */
export function styleLabel(name: string): string {
  if (name === "No Style, No Grid") return t("table.noStyleNoGrid");
  if (name === "No Style, Table Grid") return t("table.noStyleGrid");
  const m = /^(Light|Medium|Dark|Themed) Style (\d+)(?: - Accent (\d)(?:\/Accent (\d))?)?$/.exec(name);
  if (!m) return name;
  const family = t(STYLE_KEY[m[1] as keyof typeof STYLE_KEY], { n: m[2] });
  if (!m[3]) return family;
  return `${family} - ${t("table.accent", { n: m[3] })}${m[4] ? "/" + t("table.accent", { n: m[4] }) : ""}`;
}

/** 系列名稱（去掉輔色），同一系列在功能區上排成一排。 */
function familyOf(name: string): string {
  return name.replace(/ - Accent.*$/, "");
}

/** PowerPoint 圖庫的分區。 */
const GROUPS = [
  ["best", t("table.groupBest")],
  ["light", t("table.groupLight")],
  ["medium", t("table.groupMedium")],
  ["dark", t("table.groupDark")],
] as const;

function groupOf(name: string): (typeof GROUPS)[number][0] {
  if (name.startsWith("Light")) return "light";
  if (name.startsWith("Medium")) return "medium";
  if (name.startsWith("Dark")) return "dark";
  return "best";
}

const N = 5;
const CW = 9;
const CH = 6;

/** 一條框線："顏色 寬度pt 線型"。雙線、三線畫成兩條細線。 */
function Edge({ spec, x1, y1, x2, y2 }: { spec: string; x1: number; y1: number; x2: number; y2: number }) {
  if (!spec) return null;
  const [color, w, cmpd] = spec.split(" ");
  const width = Number(w) >= 2 ? 1.4 : 0.8;
  if (cmpd === "sng") return <line x1={x1} y1={y1} x2={x2} y2={y2} stroke={color} strokeWidth={width} />;
  const [dx, dy] = y1 === y2 ? [0, 0.7] : [0.7, 0];
  return (
    <>
      <line x1={x1 - dx} y1={y1 - dy} x2={x2 - dx} y2={y2 - dy} stroke={color} strokeWidth={0.5} />
      <line x1={x1 + dx} y1={y1 + dy} x2={x2 + dx} y2={y2 + dy} stroke={color} strokeWidth={0.5} />
    </>
  );
}

/** 依目前的表格樣式選項畫出的小表格，每格一條短線代表文字。 */
function StylePreview({ s }: { s: TableStyleInfo }) {
  // SVG 的 url(#id) 不能有大括號，只留英數字
  const gid = `ts-bg-${s.id.replace(/[^A-Za-z0-9]/g, "")}`;
  return (
    <svg className="ts-preview" viewBox={`-1 -1 ${N * CW + 2} ${N * CH + 2}`} aria-hidden="true">
      <rect x={-1} y={-1} width={N * CW + 2} height={N * CH + 2} fill="#fff" />
      {s.background && (
        <>
          <defs>
            <linearGradient id={gid} gradientTransform={`rotate(${s.background.angle} 0.5 0.5)`}>
              {s.background.stops.map(([pos, color], i) => (
                <stop key={i} offset={pos} stopColor={color} />
              ))}
            </linearGradient>
          </defs>
          <rect x={0} y={0} width={N * CW} height={N * CH} fill={`url(#${gid})`} />
        </>
      )}
      {s.cells.map(([fill, text, bold], i) => {
        const x = (i % N) * CW;
        const y = Math.floor(i / N) * CH;
        return (
          <g key={i}>
            {fill && <rect x={x} y={y} width={CW} height={CH} fill={fill} />}
            <line x1={x + 2} y1={y + CH / 2} x2={x + CW - 3} y2={y + CH / 2} stroke={text} strokeWidth={bold ? 1.3 : 0.7} />
          </g>
        );
      })}
      {s.cells.map(([, , , left, top, right, bottom], i) => {
        const x = (i % N) * CW;
        const y = Math.floor(i / N) * CH;
        return (
          <g key={i}>
            <Edge spec={left} x1={x} y1={y} x2={x} y2={y + CH} />
            <Edge spec={top} x1={x} y1={y} x2={x + CW} y2={y} />
            <Edge spec={right} x1={x + CW} y1={y} x2={x + CW} y2={y + CH} />
            <Edge spec={bottom} x1={x} y1={y + CH} x2={x + CW} y2={y + CH} />
          </g>
        );
      })}
    </svg>
  );
}

function StyleItem({ s, active, onPick }: { s: TableStyleInfo; active: boolean; onPick: () => void }) {
  const label = styleLabel(s.name);
  return (
    <button className={active ? "ts-item active" : "ts-item"} title={label} aria-label={label} aria-pressed={active} onMouseDown={keepFocus} onClick={onPick}>
      <StylePreview s={s} />
    </button>
  );
}

/**
 * 表格樣式：功能區上是目前樣式所屬系列的一排，「▾」打開依淺色／中等深淺／深色分區的完整圖庫，
 * 和 PowerPoint 一樣。預覽依目前表格勾選的樣式選項畫。
 */
/** PowerPoint 的排列：同一分區裡依樣式編號（淺色 1、2、3…），同系列維持原本的輔色順序。 */
function galleryOrder(styles: TableStyleInfo[]): TableStyleInfo[] {
  const key = (name: string) => {
    if (name.startsWith("No Style")) return name.includes("No Grid") ? 0 : 2;
    const m = /^Themed Style (\d+)/.exec(name);
    if (m) return Number(m[1]) * 2 - 1; // 最符合文件：無格線、佈景主題 1、表格格線、佈景主題 2
    return Number(/Style (\d+)/.exec(name)?.[1] ?? 0);
  };
  return styles.map((s, i) => ({ s, i })).sort((a, b) => key(a.s.name) - key(b.s.name) || a.i - b.i).map(({ s }) => s);
}

function StyleGallery({ styles: unordered, current, onPick }: { styles: TableStyleInfo[]; current?: string; onPick: (id: string) => void }) {
  const styles = useMemo(() => galleryOrder(unordered), [unordered]);
  const active = styles.find((s) => s.id === current);
  const family = familyOf(active?.name ?? "Medium Style 2");
  const row = styles.filter((s) => familyOf(s.name) === family);
  return (
    <div className="ts-gallery">
      <div className="ts-row-items">
        {row.map((s) => (
          <StyleItem key={s.id} s={s} active={s.id === current} onPick={() => onPick(s.id)} />
        ))}
      </div>
      <Popover
        button={(open, toggle) => (
          <button className={open ? "ts-more active" : "ts-more"} title={t("table.moreStyles")} aria-label={t("table.moreStyles")} onMouseDown={keepFocus} onClick={toggle}>
            ▾
          </button>
        )}
      >
        {(close) => (
          <div className="ts-panel">
            {GROUPS.map(([group, label]) => {
              const items = styles.filter((s) => groupOf(s.name) === group);
              if (items.length === 0) return null;
              return (
                <div key={group} className="ts-section" role="group" aria-label={label}>
                  <div className="ts-section-title">{label}</div>
                  <div className="ts-grid">
                    {items.map((s) => (
                      <StyleItem
                        key={s.id}
                        s={s}
                        active={s.id === current}
                        onPick={() => {
                          onPick(s.id);
                          close();
                        }}
                      />
                    ))}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Popover>
    </div>
  );
}

export function TableDesignTab({ status, styles: loadStyles, run }: { status: Status; styles: (flags: TableFlagsInfo) => TableStyleInfo[]; run: (c: Command) => void }) {
  const [borderColor, setBorderColor] = useState("#000000");
  const [borderWidth, setBorderWidth] = useState(1);
  const flags = status.tableFlags ?? {};
  const flagKey = FLAGS.map(([k]) => (flags[k] ? "1" : "0")).join("");
  // 勾選的樣式選項改變時，預覽跟著重算（flags 每次都是新物件，所以用 flagKey 判斷）
  const styles = useMemo(() => loadStyles(flags), [loadStyles, flagKey]);
  return (
    <>
      <Group label={t("table.styleOptions")}>
        <div className="ts-flags">
          {FLAGS.map(([key, label]) => (
            <label key={key} className="ts-flag" onMouseDown={keepFocus}>
              <input type="checkbox" checked={!!flags[key]} onChange={(e) => run({ kind: "tableFlag", flag: key, on: e.target.checked })} />
              {label}
            </label>
          ))}
        </div>
      </Group>
      <Group label={t("table.styles")}>
        <StyleGallery styles={styles} current={status.tableStyle} onPick={(id) => run({ kind: "tableStyle", id })} />
      </Group>
      <Group label={t("table.shadingBorders")}>
        <div className="rb-col">
          <ColorPicker icon={icons.fill} label={t("table.shading")} noneLabel={t("table.noShading")} onPick={(color) => run({ kind: "cellFill", color })} />
          <Popover
            button={(open, toggle) => (
              <button className={open ? "rb-btn active" : "rb-btn"} title={t("table.borders")} onClick={toggle} onMouseDown={keepFocus}>
                {icons.borders}
                <span>{t("table.borders")}</span>
              </button>
            )}
          >
            {(close) => (
              <div className="border-panel">
                <div className="border-options">
                  <label className="rb-field">
                    {t("design.color")}
                    <input type="color" value={borderColor} onChange={(e) => setBorderColor(e.target.value)} />
                  </label>
                  <label className="rb-field">
                    {t("design.width")}
                    <select value={borderWidth} onChange={(e) => setBorderWidth(Number(e.target.value))}>
                      {[0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6].map((w) => (
                        <option key={w} value={w}>
                          {w} pt
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                {BORDERS.map(([which, label]) => (
                  <button
                    key={which}
                    className="border-item"
                    onMouseDown={keepFocus}
                    onClick={() => {
                      run({ kind: "cellBorders", which, color: borderColor, width: borderWidth });
                      close();
                    }}
                  >
                    {label}
                  </button>
                ))}
              </div>
            )}
          </Popover>
        </div>
      </Group>
    </>
  );
}

export function TableLayoutTab({ status, run }: { status: Status; run: (c: Command) => void }) {
  const [rows, setRows] = useState(1);
  const [cols, setCols] = useState(2);
  const table = (command: "rowAbove" | "rowBelow" | "colLeft" | "colRight" | "deleteRow" | "deleteCol") => run({ kind: "table", command });
  return (
    <>
      <Group label={t("table.rowsColumns")}>
        <Button large icon={icons.rowAbove} label={t("table.insertAbove")} onClick={() => table("rowAbove")} />
        <Button large icon={icons.rowBelow} label={t("table.insertBelow")} onClick={() => table("rowBelow")} />
        <Button large icon={icons.colLeft} label={t("table.insertLeft")} onClick={() => table("colLeft")} />
        <Button large icon={icons.colRight} label={t("table.insertRight")} onClick={() => table("colRight")} />
      </Group>
      <Group label={t("table.delete")}>
        <div className="rb-col">
          <Button icon={icons.deleteRow} label={t("table.deleteRows")} onClick={() => table("deleteRow")} />
          <Button icon={icons.deleteCol} label={t("table.deleteColumns")} onClick={() => table("deleteCol")} />
        </div>
      </Group>
      <Group label={t("table.merge")}>
        <Button large icon={icons.merge} label={t("table.mergeCells")} disabled={!status.canMerge} onClick={() => run({ kind: "tableMerge" })} />
        <Popover button={(open, toggle) => <Button large active={open} icon={icons.split} label={t("table.splitCells")} onClick={toggle} />}>
          {(close) => (
            <div className="split-panel">
              <label className="rb-field">
                {t("table.columns")}
                <input type="number" min={1} max={20} value={cols} onChange={(e) => setCols(Math.max(1, Number(e.target.value)))} />
              </label>
              <label className="rb-field">
                {t("table.rows")}
                <input type="number" min={1} max={20} value={rows} onChange={(e) => setRows(Math.max(1, Number(e.target.value)))} />
              </label>
              <button
                className="primary"
                onClick={() => {
                  run({ kind: "tableSplit", rows, cols });
                  close();
                }}
              >
                {t("common.ok")}
              </button>
            </div>
          )}
        </Popover>
      </Group>
      <Group label={t("group.align")}>
        <div className="rb-col">
          <Button icon={icons.alignTop} label={t("table.alignTop")} active={status.cellAnchor === "top"} onClick={() => run({ kind: "cellAnchor", anchor: "top" })} />
          <Button icon={icons.alignMiddle} label={t("table.centerVertically")} active={status.cellAnchor === "middle"} onClick={() => run({ kind: "cellAnchor", anchor: "middle" })} />
          <Button icon={icons.alignBottom} label={t("table.alignBottom")} active={status.cellAnchor === "bottom"} onClick={() => run({ kind: "cellAnchor", anchor: "bottom" })} />
        </div>
      </Group>
    </>
  );
}
