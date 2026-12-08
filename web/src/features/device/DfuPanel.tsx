import { useEffect, useMemo, useState } from "react";

import { isTauri } from "../../api/client";
import type { FirmwareEntry } from "../../api/types";
import { pickOpenFile, pickSaveFile, type FileFilter } from "../../lib/files";
import { resolveFirmwareUpdateState } from "../../lib/firmwareVersion";
import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Collapsible } from "../../ui/Collapsible";
import { Dialog } from "../../ui/Dialog";
import { Field } from "../../ui/Field";
import { Switch } from "../../ui/Switch";

const BIN_FILTERS: FileFilter[] = [
  { name: "固件 / 备份（.bin）", extensions: ["bin"] },
  { name: "所有文件", extensions: ["*"] },
];

/** DFU 状态轮询间隔：纯枚举不开设备，2.5 s 足够让「按了 Esc」立刻反映到界面上。 */
const STATUS_POLL_MS = 2500;

function defaultBackupName(): string {
  return `nut108_backup_${Math.floor(Date.now() / 1000)}.bin`;
}

function kb(bytes: number): string {
  return `${(bytes / 1024).toFixed(1)} KiB`;
}

function PathInput({
  value,
  onChange,
  label,
  testId,
  placeholder = "文件路径",
}: {
  value: string;
  onChange: (value: string) => void;
  label: string;
  testId: string;
  placeholder?: string;
}) {
  return (
    <input
      type="text"
      value={value}
      aria-label={label}
      data-testid={testId}
      placeholder={placeholder}
      className="h-8 w-full rounded-sm border border-stroke-strong bg-surface-0 px-2 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent"
      onChange={(event) => {
        onChange(event.target.value);
      }}
    />
  );
}

/** 一次待确认的高级操作：必须原样输入提示词才允许执行。 */
interface TypedAsk {
  word: string;
  title: string;
  body: string;
  confirmLabel: string;
  run: () => Promise<void>;
}

/**
 * 刷机（DFU）面板。
 *
 * 普通用户路径只有两个动作：**一键更新** / **一键还原官方固件**。两者都用
 * 编译期内置的固件（见 `firmware/`），点一下——确认——看进度，不需要记路径、
 * 不需要判断 SHA-256。
 *
 * 自定义刷写、整片备份、从备份恢复、复位与读芯片信息全部收进「高级选项」，
 * 且自定义刷写要求「解锁开关 + 原样输入『刷写』」两道门。上一版把它们平铺在
 * 面板里，误触一次就是整片擦写。
 *
 * 误操作拦截都在按钮旁边写明原因（`dfu-block-*`），而不是只把按钮置灰：
 * 「灰了不知道为什么」本身就是一类误操作来源。
 */
export function DfuPanel() {
  const status = useApp((state) => state.dfuStatus);
  const info = useApp((state) => state.dfuInfo);
  const progress = useApp((state) => state.dfuProgress);
  const busy = useApp((state) => state.busy);
  const catalog = useApp((state) => state.firmwareCatalog);
  const latestFirmware = useApp((state) => state.firmwareLatest);
  const firmwareLatestError = useApp((state) => state.firmwareLatestError);
  const checkFirmwareUpdate = useApp((state) => state.checkFirmwareUpdate);
  const device = useApp((state) => state.snapshot.device);
  const refreshDfuStatus = useApp((state) => state.refreshDfuStatus);
  const readDfuInfo = useApp((state) => state.readDfuInfo);
  const refreshFirmwareCatalog = useApp((state) => state.refreshFirmwareCatalog);
  const dfuInstall = useApp((state) => state.dfuInstall);
  const dfuBackup = useApp((state) => state.dfuBackup);
  const dfuFlash = useApp((state) => state.dfuFlash);
  const dfuRestore = useApp((state) => state.dfuRestore);
  const dfuReset = useApp((state) => state.dfuReset);
  const confirm = useConfirm((state) => state.confirm);

  const [unlocked, setUnlocked] = useState(false);
  const [backupPath, setBackupPath] = useState("");
  const [firmwarePath, setFirmwarePath] = useState("");
  const [sha256, setSha256] = useState("");
  const [verify, setVerify] = useState(true);
  const [resetAfter, setResetAfter] = useState(true);
  const [restorePath, setRestorePath] = useState("");
  const [typed, setTyped] = useState<TypedAsk | null>(null);
  const [typedValue, setTypedValue] = useState("");
  const [lastResult, setLastResult] = useState<{ ok: boolean; text: string } | null>(null);

  const inDfu = (status?.devices.length ?? 0) > 0;
  const busyNow = busy !== null;
  const updateEntry = useMemo(
    () => catalog?.entries.find((entry) => entry.id === "update") ?? null,
    [catalog],
  );
  const stockEntry = useMemo(
    () => catalog?.entries.find((entry) => entry.id === "stock") ?? null,
    [catalog],
  );
  // 设备固件 vs 仓库最新：只对第三方固件（69.x）判断；原厂固件不参与。
  const firmwareState = useMemo(
    () =>
      resolveFirmwareUpdateState({
        deviceVersion: device?.firmware_version ?? null,
        deviceKind: device?.firmware_kind ?? null,
        bundledVersion: updateEntry?.version ?? null,
        remoteVersion: latestFirmware?.version ?? null,
      }),
    [device?.firmware_version, device?.firmware_kind, updateEntry?.version, latestFirmware?.version],
  );

  useEffect(() => {
    void refreshDfuStatus();
    void refreshFirmwareCatalog();
  }, [refreshDfuStatus, refreshFirmwareCatalog]);

  // 进入 DFU 是用户手动动作（连着线直接按 Fn + 右 Shift + Esc，不用拔电），界面必须自己发现它，
  // 而不是让用户每按一次就去点「刷新状态」。
  useEffect(() => {
    const timer = window.setInterval(() => {
      void refreshDfuStatus();
    }, STATUS_POLL_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [refreshDfuStatus]);

  /** 一键动作为什么不能点：返回一句话，`null` 表示可点。 */
  function blockReason(entry: FirmwareEntry | null, target: "update" | "stock"): string | null {
    if (busyNow) {
      return "正在执行其他操作，请等它结束";
    }
    if (!catalog) {
      return "还没读到固件目录（后台服务未就绪）";
    }
    if (catalog.problem) {
      return catalog.problem;
    }
    if (!entry) {
      return target === "update"
        ? "程序里没有内置更新固件，请重新安装完整版本"
        : "程序里没有内置原厂固件，请重新安装完整版本";
    }
    if (!entry.available) {
      return entry.problem ?? "固件不可用";
    }
    if (!inDfu) {
      return status?.app_present
        ? "键盘还在应用模式：直接按 Fn + 右 Shift + Esc 进入 DFU（不用拔线）"
        : "没检测到 DFU 设备：先用 USB 线连上键盘，再按 Fn + 右 Shift + Esc（不用拔线重插）";
    }
    return null;
  }

  const updateBlock = blockReason(updateEntry, "update");
  const stockBlock = blockReason(stockEntry, "stock");

  async function runInstall(target: "update" | "stock"): Promise<void> {
    const entry = target === "update" ? updateEntry : stockEntry;
    if (!entry) {
      return;
    }
    const isUpdate = target === "update";
    const ok = await confirm({
      title: isUpdate ? `把键盘固件更新到 ${entry.version}？` : "把键盘刷回官方原厂固件？",
      body: isUpdate
        ? [
            `目标：${entry.label} ${entry.version}（${kb(entry.size)}）`,
            `SHA-256 ${entry.sha256}`,
            "",
            "刷写会覆盖整个应用区且不可撤销。过程中不要拔 USB、不要退出程序；",
            "刷完会自动复位，键盘重新上线即完成。EEPROM 里的键位与灯效通常保留，",
            "但跨大版本升级仍可能被重置——完成后请核对键位。",
          ].join("\n")
        : [
            `目标：${entry.label}（${kb(entry.size)}，厂商未公开版本号）`,
            `SHA-256 ${entry.sha256}`,
            "",
            "刷回原厂后：音乐律动、装饰灯、逐键上色这些扩展能力将不可用，",
            "对应界面会置灰提示升级。刷写覆盖整个应用区且不可撤销。",
            "键位与灯效设置留在 EEPROM，若表现异常请重新应用一次方案。",
          ].join("\n"),
      confirmLabel: isUpdate ? "开始更新" : "开始还原",
      danger: !isUpdate,
    });
    if (!ok) {
      return;
    }
    setLastResult(null);
    const report = await dfuInstall(target);
    if (!report) {
      setLastResult({ ok: false, text: `${entry.label} 没有写入成功，原因见上方提示` });
      return;
    }
    setLastResult({
      ok: true,
      text: report.app_back
        ? `已写入 ${report.label} ${report.version}（${report.pages} 页），键盘回到应用模式`
        : `已写入 ${report.label} ${report.version}（${report.pages} 页），但没等到应用模式上线：点「复位到应用模式」或拔插 USB`,
    });
  }

  async function pickBackupPath(): Promise<void> {
    const picked = await pickSaveFile(backupPath || defaultBackupName(), BIN_FILTERS);
    if (picked) {
      setBackupPath(picked);
    }
  }

  async function pickFirmware(): Promise<void> {
    const picked = await pickOpenFile(BIN_FILTERS);
    if (picked) {
      setFirmwarePath(picked);
    }
  }

  async function pickRestore(): Promise<void> {
    const picked = await pickOpenFile(BIN_FILTERS);
    if (picked) {
      setRestorePath(picked);
    }
  }

  async function runBackup(): Promise<void> {
    const path = backupPath.trim() || defaultBackupName();
    const ok = await confirm({
      title: "备份整片 flash？",
      body: `将读取应用区整片 flash 并写到 ${path}，同名 .json 记录 SHA-256。只读操作，不改动设备内容。`,
      confirmLabel: "开始备份",
    });
    if (!ok) {
      return;
    }
    await dfuBackup(path);
  }

  /** 自定义刷写：解锁开关之外，还要原样输入「刷写」。 */
  async function askCustomFlash(): Promise<void> {
    const path = firmwarePath.trim();
    if (!path) {
      return;
    }
    setTypedValue("");
    setTyped({
      word: "刷写",
      title: "自定义固件刷写（覆盖应用区，不可撤销）",
      body: [
        `将把 ${path} 刷进应用区${sha256.trim() ? `，并先校验 SHA-256 ${sha256.trim().slice(0, 12)}…` : "（未填 SHA-256，无法校验来源）"}。`,
        "",
        "这条路不经过一键更新的固件目录：刷错固件可能让键盘无法启动，只能再刷回备份。",
        "请确认已备份当前 flash。继续请在下方原样输入「刷写」。",
      ].join("\n"),
      confirmLabel: "刷写固件",
      run: async () => {
        setLastResult(null);
        const report = await dfuFlash(path, sha256.trim() || null, verify, resetAfter);
        if (report) {
          setLastResult({
            ok: true,
            text: `自定义固件写入完成（${report.pages} 页）${report.app_back ? "，键盘回到应用模式" : "，但没等到应用模式上线"}`,
          });
        }
      },
    });
  }

  /** 从备份恢复：同样要原样输入「恢复」。 */
  async function askRestore(): Promise<void> {
    const path = restorePath.trim();
    if (!path) {
      return;
    }
    setTypedValue("");
    setTyped({
      word: "恢复",
      title: "从备份恢复（覆盖应用区，不可撤销）",
      body: [
        `将把备份 ${path} 刷回应用区（同名 .json 存在时会校验 SHA-256）。`,
        "",
        "这会覆盖当前固件且不可撤销。继续请在下方原样输入「恢复」。",
      ].join("\n"),
      confirmLabel: "恢复备份",
      run: async () => {
        setLastResult(null);
        const report = await dfuRestore(path);
        if (report) {
          setLastResult({ ok: true, text: `备份已恢复（${report.pages} 页）` });
        }
      },
    });
  }

  const percent =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.done / progress.total) * 100))
      : null;
  const phaseLabel =
    progress?.phase === "backup" ? "读备份" : progress?.phase === "restore" ? "还原" : "写入";

  const stateBadge = inDfu
    ? { tone: "success" as const, text: `DFU 已就绪${status && status.devices.length > 1 ? `（${status.devices.length} 台）` : ""}` }
    : { tone: "neutral" as const, text: "等待进入 DFU" };

  return (
    <div className="flex w-full flex-col gap-2 border-t border-stroke pt-3" data-testid="dfu-panel">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-sm text-ink">刷机（DFU）</span>
        <Badge tone={stateBadge.tone} testId="dfu-device-badge">
          {stateBadge.text}
        </Badge>
        <Badge tone={status?.app_present ? "success" : "neutral"}>
          应用模式 {status?.app_present ? "在线" : "不在"}
        </Badge>
        {device?.firmware_version ? (
          <span className="flex flex-wrap items-center gap-1.5" data-testid="dfu-fw-state">
            <span className="num text-xs text-faint">当前固件 {device.firmware_version}</span>
            {firmwareState.outdated ? (
              <Badge tone="warning" testId="dfu-fw-outdated">
                可更新到 {firmwareState.targetVersion}
              </Badge>
            ) : firmwareState.thirdParty && firmwareState.targetVersion ? (
              <Badge tone="success" testId="dfu-fw-latest">
                已是最新
              </Badge>
            ) : (
              <Badge tone="neutral" testId="dfu-fw-stock">
                原厂固件 · 不检测版本
              </Badge>
            )}
            {firmwareState.remoteAheadOfBundle ? (
              <span className="text-xs text-warning" title="一键更新只能刷程序内置版本；新版本需要用高级选项刷 release 包">
                官方已发布 {firmwareState.remoteVersion}
              </span>
            ) : null}
            {firmwareLatestError ? (
              <span
                className="text-xs text-faint"
                data-testid="dfu-fw-error"
                title={firmwareLatestError}
              >
                版本检测失败（不影响刷机）
              </span>
            ) : null}
          </span>
        ) : null}
        <div className="ml-auto flex items-center gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={busyNow}
            data-testid="dfu-refresh"
            onClick={() => {
              void refreshDfuStatus();
              void refreshFirmwareCatalog();
              // 用户主动点：绕过 30 分钟缓存，重取仓库最新版本。
              void checkFirmwareUpdate(true);
            }}
          >
            重新检测
          </Button>
        </div>
      </div>

      {inDfu ? null : (
        <Collapsible title={<span className="text-xs">如何进入 DFU / 首次装驱动</span>} testId="dfu-help">
          <ol className="flex list-none flex-col gap-1 pl-0 text-xs text-ink-2" data-testid="dfu-steps">
            <li>① 用 USB 线连接键盘（无线模式下进不了 bootloader）。</li>
            <li>
              ② 键盘保持连着，直接按 <span className="num">Fn + 右 Shift + Esc</span>；灯全灭、应用模式消失即成功。
              <span className="text-faint">（不用拔线、不用断电、不用重插；本机实测单按 Esc 无效，须带 Fn + 右 Shift。）</span>
            </li>
            <li>
              ③ 首次使用要在 Zadig 里把 <span className="num">342D:DFA0</span> 绑到 WinUSB，否则会报
              “没有找到 DFU 设备”。
            </li>
            <li className="text-faint">
              刷写过程中不要拔线、不要退出程序；完成后键盘会自动复位回应用模式。
            </li>
          </ol>
        </Collapsible>
      )}

      <div className="grid gap-2 md:grid-cols-2">
        <div
          className="flex items-center gap-2.5 rounded-sm border border-stroke bg-surface-1 px-2.5 py-1.5"
          data-testid="dfu-update-card"
        >
          <Button
            variant="primary"
            className="shrink-0"
            disabled={updateBlock !== null}
            data-testid="dfu-update-run"
            onClick={() => {
              void runInstall("update");
            }}
          >
            一键更新
          </Button>
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="flex items-center gap-1.5 text-xs text-ink">
              {updateEntry?.label ?? "SignalRGB 自定义固件"}
              <Badge tone="accent" testId="dfu-update-version">
                {updateEntry?.version ?? "—"}
              </Badge>
            </span>
            <span className="truncate text-[11px] text-ink-2" title={updateEntry?.sha256 ?? ""}>
              {updateEntry
                ? `${kb(updateEntry.size)} · SHA ${updateEntry.sha256.slice(0, 12)}… · 只覆盖应用区`
                : "律动、装饰灯、逐键上色所需固件"}
            </span>
            {updateBlock ? (
              <span className="text-xs text-warning" data-testid="dfu-update-block">
                {updateBlock}
              </span>
            ) : null}
          </div>
        </div>

        <div
          className="flex items-center gap-2.5 rounded-sm border border-stroke bg-surface-1 px-2.5 py-1.5"
          data-testid="dfu-stock-card"
        >
          <Button
            variant="danger"
            className="shrink-0"
            disabled={stockBlock !== null}
            data-testid="dfu-stock-run"
            onClick={() => {
              void runInstall("stock");
            }}
          >
            一键还原官方固件
          </Button>
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="flex items-center gap-1.5 text-xs text-ink">
              {stockEntry?.label ?? "原厂固件"}
              <Badge tone="neutral" testId="dfu-stock-version">
                {stockEntry ? "厂商原厂" : "—"}
              </Badge>
            </span>
            <span className="truncate text-[11px] text-ink-2" title={stockEntry?.sha256 ?? ""}>
              {stockEntry
                ? `${kb(stockEntry.size)} · SHA ${stockEntry.sha256.slice(0, 12)}… · 刷完律动/上色层不可用`
                : "回到出厂状态，排障与送修前用"}
            </span>
            {stockBlock ? (
              <span className="text-xs text-warning" data-testid="dfu-stock-block">
                {stockBlock}
              </span>
            ) : null}
          </div>
        </div>
      </div>

      {percent === null ? null : (
        <div className="flex items-center gap-2" role="status" data-testid="dfu-progress">
          <span className="num w-24 shrink-0 text-xs text-ink-2">
            {phaseLabel} {percent}%
          </span>
          <span className="h-2 flex-1 overflow-hidden rounded-pill border border-stroke bg-surface-2">
            <span className="block h-full bg-accent transition-[width] duration-75" style={{ width: `${percent}%` }} />
          </span>
        </div>
      )}

      {lastResult ? (
        <div
          className={`rounded-sm border-l-2 bg-surface-1 px-2.5 py-1.5 text-xs ${
            lastResult.ok ? "border-success text-ink-2" : "border-danger text-ink"
          }`}
          data-testid="dfu-result"
        >
          {lastResult.text}
        </div>
      ) : null}

      <Collapsible
        title={<span className="text-xs">高级选项（自定义固件 / 备份 / 恢复 / 复位）</span>}
        testId="dfu-advanced"
      >
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="ghost"
              disabled={busyNow || !inDfu}
              data-testid="dfu-info"
              onClick={() => {
                void readDfuInfo();
              }}
            >
              读取芯片信息
            </Button>
            <Button
              size="sm"
              variant="subtle"
              disabled={busyNow || !inDfu}
              data-testid="dfu-reset"
              onClick={() => {
                void dfuReset();
              }}
            >
              复位到应用模式
            </Button>
            <span className="text-xs text-faint">复位只让 bootloader 跳回应用区，不写 flash。</span>
          </div>

          {info ? (
            <div
              className="num flex flex-wrap gap-x-6 gap-y-1 text-xs text-ink-2"
              data-testid="dfu-info-text"
            >
              <span>bootloader {info.bootloader}</span>
              <span>芯片 0x{info.chip_id.toString(16).toUpperCase().padStart(8, "0")}</span>
              <span>flash {Math.round(info.flash_size / 1024)} KiB</span>
              <span>SRAM {Math.round(info.sram_size / 1024)} KiB</span>
              <span>应用区 0x08000000..0x{info.app_limit.toString(16).toUpperCase()}</span>
            </div>
          ) : null}

          <div className="flex flex-wrap items-start gap-x-6 gap-y-3">
            <Field label="备份整片 flash（只读）" className="w-72" testId="dfu-backup">
              <div className="flex items-center gap-1.5">
                <PathInput
                  value={backupPath}
                  onChange={setBackupPath}
                  label="备份文件路径"
                  testId="dfu-backup-path"
                  placeholder="留空则写到当前目录"
                />
                {isTauri ? (
                  <Button size="sm" variant="ghost" onClick={() => void pickBackupPath()}>
                    选择…
                  </Button>
                ) : null}
              </div>
              <Button
                size="sm"
                variant="ghost"
                className="w-fit"
                disabled={busyNow || !inDfu}
                data-testid="dfu-backup-run"
                onClick={() => {
                  void runBackup();
                }}
              >
                整片备份
              </Button>
              <span className="text-xs text-faint">
                刷任何非目录固件之前先备份：它是唯一能原样刷回来的东西。
              </span>
            </Field>

            <Field label="自定义固件（危险）" className="w-80" testId="dfu-flash">
              <div className="flex items-center gap-1.5">
                <PathInput
                  value={firmwarePath}
                  onChange={setFirmwarePath}
                  label="固件文件路径"
                  testId="dfu-firmware-path"
                />
                {isTauri ? (
                  <Button size="sm" variant="ghost" onClick={() => void pickFirmware()}>
                    选择…
                  </Button>
                ) : null}
              </div>
              <PathInput
                value={sha256}
                onChange={setSha256}
                label="预期 SHA-256（可空）"
                testId="dfu-sha256"
                placeholder="预期 SHA-256，留空则不校验来源"
              />
              <div className="flex flex-wrap items-center gap-4">
                <Switch checked={verify} onChange={setVerify} label="逐页读回校验" testId="dfu-verify" />
                <Switch checked={resetAfter} onChange={setResetAfter} label="刷完复位" testId="dfu-reset-after" />
              </div>
              <Switch
                checked={unlocked}
                onChange={setUnlocked}
                label="我已进入 DFU 模式，并了解刷写不可撤销"
                testId="dfu-unlock-switch"
              />
              <Button
                size="sm"
                variant="danger"
                className="w-fit"
                disabled={busyNow || !unlocked || !inDfu || !firmwarePath.trim()}
                data-testid="dfu-flash-run"
                onClick={() => {
                  void askCustomFlash();
                }}
              >
                刷写固件…
              </Button>
              <span className="text-xs text-faint">
                读保护不会自动解锁（写选项字节等于整片擦除）；遇到读保护请用官方工具的 -t 处理。
              </span>
            </Field>

            <Field label="从备份恢复（危险）" className="w-72" testId="dfu-restore">
              <div className="flex items-center gap-1.5">
                <PathInput
                  value={restorePath}
                  onChange={setRestorePath}
                  label="备份文件路径"
                  testId="dfu-restore-path"
                />
                {isTauri ? (
                  <Button size="sm" variant="ghost" onClick={() => void pickRestore()}>
                    选择…
                  </Button>
                ) : null}
              </div>
              <Button
                size="sm"
                variant="danger"
                className="w-fit"
                disabled={busyNow || !unlocked || !inDfu || !restorePath.trim()}
                data-testid="dfu-restore-run"
                onClick={() => {
                  void askRestore();
                }}
              >
                恢复备份…
              </Button>
              {unlocked ? null : (
                <span className="text-xs text-faint">
                  恢复同样覆盖应用区，执行前需要在上面的开关里确认已进入 DFU。
                </span>
              )}
            </Field>
          </div>
        </div>
      </Collapsible>

      <Dialog
        open={typed !== null}
        onOpenChange={(open) => {
          if (!open) {
            setTyped(null);
          }
        }}
        title={typed?.title ?? ""}
        testId="dfu-typed-dialog"
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setTyped(null);
              }}
            >
              取消
            </Button>
            <Button
              variant="danger"
              data-testid="dfu-typed-ok"
              disabled={typedValue.trim() !== (typed?.word ?? "")}
              onClick={() => {
                const ask = typed;
                setTyped(null);
                if (ask) {
                  void ask.run();
                }
              }}
            >
              {typed?.confirmLabel ?? "继续"}
            </Button>
          </>
        }
      >
        <p className="text-sm leading-relaxed whitespace-pre-wrap text-ink-2">{typed?.body ?? ""}</p>
        <div className="mt-3 flex items-center gap-2">
          <input
            type="text"
            value={typedValue}
            autoFocus
            aria-label={`输入「${typed?.word ?? ""}」以确认`}
            data-testid="dfu-typed-input"
            className="h-9 w-40 rounded-sm border border-stroke-strong bg-surface-0 px-3 text-sm text-ink"
            onChange={(event) => {
              setTypedValue(event.target.value);
            }}
          />
          <span className="text-xs text-faint">原样输入「{typed?.word ?? "…"}」才能继续</span>
        </div>
      </Dialog>
    </div>
  );
}
