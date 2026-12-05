import { useEffect, useState } from "react";

import { isTauri } from "../../api/client";
import { pickOpenFile, pickSaveFile, type FileFilter } from "../../lib/files";
import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { Switch } from "../../ui/Switch";

const BIN_FILTERS: FileFilter[] = [
  { name: "固件 / 备份（.bin）", extensions: ["bin"] },
  { name: "所有文件", extensions: ["*"] },
];

function defaultBackupName(): string {
  return `nut108_backup_${Math.floor(Date.now() / 1000)}.bin`;
}

function PathInput({
  value,
  onChange,
  label,
  testId,
}: {
  value: string;
  onChange: (value: string) => void;
  label: string;
  testId: string;
}) {
  return (
    <input
      type="text"
      value={value}
      aria-label={label}
      data-testid={testId}
      placeholder="文件路径"
      className="h-8 w-full rounded-sm border border-stroke-strong bg-surface-0 px-2 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent"
      onChange={(event) => {
        onChange(event.target.value);
      }}
    />
  );
}

/**
 * 刷机（DFU）面板：WB32 私有协议，只能在 bootloader 模式下操作。
 *
 * 危险操作默认锁死：必须先勾选「我已进入 DFU 模式」，再点按钮并过确认框；
 * 刷写/恢复都会覆盖应用区且不可撤销。读保护不自动解锁，只提示走官方工具。
 */
export function DfuPanel() {
  const status = useApp((state) => state.dfuStatus);
  const info = useApp((state) => state.dfuInfo);
  const progress = useApp((state) => state.dfuProgress);
  const busy = useApp((state) => state.busy);
  const refreshDfuStatus = useApp((state) => state.refreshDfuStatus);
  const readDfuInfo = useApp((state) => state.readDfuInfo);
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

  const disabled = busy !== null;
  const inDfu = (status?.devices.length ?? 0) > 0;

  useEffect(() => {
    void refreshDfuStatus();
  }, [refreshDfuStatus]);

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

  async function runFlash(): Promise<void> {
    if (!firmwarePath.trim()) {
      return;
    }
    const ok = await confirm({
      title: "刷写固件并覆盖应用区？",
      body: `将把 ${firmwarePath.trim()} 刷进应用区${
        sha256.trim() ? `，并先校验 SHA-256 ${sha256.trim().slice(0, 12)}…` : ""
      }。\n\n这会覆盖整个应用区且不可撤销；刷错固件可能让键盘无法启动，只能再刷回备份。请确认已备份当前 flash。`,
      confirmLabel: "刷写固件",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await dfuFlash(firmwarePath.trim(), sha256.trim() || null, verify, resetAfter);
  }

  async function runRestore(): Promise<void> {
    if (!restorePath.trim()) {
      return;
    }
    const ok = await confirm({
      title: "从备份恢复并覆盖应用区？",
      body: `将把备份 ${restorePath.trim()} 刷回应用区（同名 .json 存在时会校验 SHA-256）。\n\n这会覆盖当前固件且不可撤销。`,
      confirmLabel: "恢复备份",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await dfuRestore(restorePath.trim());
  }

  const percent =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.done / progress.total) * 100))
      : null;

  return (
    <div className="flex w-full flex-col gap-3 border-t border-stroke pt-3" data-testid="dfu-panel">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-sm text-ink">刷机（DFU）</span>
        <Badge tone={status?.app_present ? "success" : "neutral"}>
          应用模式 {status?.app_present ? "在线" : "不在"}
        </Badge>
        <Badge tone={inDfu ? "accent" : "neutral"} testId="dfu-device-badge">
          DFU 模式 {inDfu ? `${status?.devices.length} 台` : "不在"}
        </Badge>
        <span className="text-xs text-faint">
          需要先让键盘进 bootloader（按住 Esc 上电），并用 Zadig 把 342D:DFA0 绑到 WinUSB。
        </span>
        <div className="ml-auto flex items-center gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            data-testid="dfu-refresh"
            onClick={() => {
              void refreshDfuStatus();
            }}
          >
            刷新状态
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled || !inDfu}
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
            disabled={disabled || !inDfu}
            data-testid="dfu-reset"
            onClick={() => {
              void dfuReset();
            }}
          >
            复位到应用模式
          </Button>
        </div>
      </div>

      {info ? (
        <div className="num flex flex-wrap gap-x-6 gap-y-1 text-xs text-ink-2" data-testid="dfu-info-text">
          <span>bootloader {info.bootloader}</span>
          <span>芯片 0x{info.chip_id.toString(16).toUpperCase().padStart(8, "0")}</span>
          <span>flash {Math.round(info.flash_size / 1024)} KiB</span>
          <span>SRAM {Math.round(info.sram_size / 1024)} KiB</span>
          <span>应用区 0x08000000..0x{info.app_limit.toString(16).toUpperCase()}</span>
        </div>
      ) : null}

      {percent === null ? null : (
        <div className="flex items-center gap-2" role="status">
          <span className="num w-24 shrink-0 text-xs text-ink-2">
            {progress?.phase === "backup" ? "读取" : progress?.phase === "restore" ? "恢复" : "写入"}{" "}
            {percent}%
          </span>
          <span className="h-2 flex-1 overflow-hidden rounded-pill border border-stroke bg-surface-2">
            <span className="block h-full bg-accent transition-[width] duration-75" style={{ width: `${percent}%` }} />
          </span>
        </div>
      )}

      <div className="flex flex-wrap items-start gap-x-6 gap-y-3">
        <Field label="备份（只读）" className="w-72" testId="dfu-backup">
          <div className="flex items-center gap-1.5">
            <PathInput value={backupPath} onChange={setBackupPath} label="备份文件路径" testId="dfu-backup-path" />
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
            disabled={disabled || !inDfu}
            data-testid="dfu-backup-run"
            onClick={() => {
              void runBackup();
            }}
          >
            整片备份
          </Button>
        </Field>

        <Field label="刷写固件（危险）" className="w-80" testId="dfu-flash">
          <div className="flex items-center gap-1.5">
            <PathInput value={firmwarePath} onChange={setFirmwarePath} label="固件文件路径" testId="dfu-firmware-path" />
            {isTauri ? (
              <Button size="sm" variant="ghost" onClick={() => void pickFirmware()}>
                选择…
              </Button>
            ) : null}
          </div>
          <PathInput value={sha256} onChange={setSha256} label="预期 SHA-256（可空）" testId="dfu-sha256" />
          <div className="flex flex-wrap items-center gap-4">
            <Switch checked={verify} onChange={setVerify} label="逐页读回校验" testId="dfu-verify" />
            <Switch checked={resetAfter} onChange={setResetAfter} label="刷完复位" testId="dfu-reset-after" />
          </div>
          <Button
            size="sm"
            variant="danger"
            className="w-fit"
            disabled={disabled || !unlocked || !inDfu || !firmwarePath.trim()}
            data-testid="dfu-flash-run"
            onClick={() => {
              void runFlash();
            }}
          >
            刷写固件
          </Button>
        </Field>

        <Field label="从备份恢复（危险）" className="w-72" testId="dfu-restore">
          <div className="flex items-center gap-1.5">
            <PathInput value={restorePath} onChange={setRestorePath} label="备份文件路径" testId="dfu-restore-path" />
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
            disabled={disabled || !unlocked || !inDfu || !restorePath.trim()}
            data-testid="dfu-restore-run"
            onClick={() => {
              void runRestore();
            }}
          >
            恢复备份
          </Button>
        </Field>

        <Field label="解锁危险操作" className="w-72" testId="dfu-unlock">
          <Switch
            checked={unlocked}
            onChange={setUnlocked}
            label="我已进入 DFU 模式，并了解刷写/恢复不可撤销"
            testId="dfu-unlock-switch"
          />
          <span className="text-xs text-faint">
            读保护不会自动解锁（写选项字节等于整片擦除）；遇到读保护请用官方工具的 -t 处理。
          </span>
        </Field>
      </div>
    </div>
  );
}
