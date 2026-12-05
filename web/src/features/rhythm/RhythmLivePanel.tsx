import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Switch } from "../../ui/Switch";
import { Spectrum } from "./Spectrum";

interface Props {
  busy: boolean;
  deviceReady: boolean;
}

/**
 * 律动实时面板：唯一订阅完整 `rhythm` 的地方。
 *
 * 后端每 100 ms 推一次 21 段电平，`rhythm` 对象因此每 100 ms 换新。
 * 单独拆出来后，配置坞里的滑条/下拉不会跟着 10 Hz 重建。
 */
export function RhythmLivePanel({ busy, deviceReady }: Props) {
  const rhythm = useApp((state) => state.rhythm);
  const setRhythm = useApp((state) => state.setRhythm);
  const pauseRhythm = useApp((state) => state.pauseRhythm);
  const resumeRhythm = useApp((state) => state.resumeRhythm);
  const confirm = useConfirm((state) => state.confirm);

  async function toggleRhythm(on: boolean): Promise<void> {
    // 用 getState 读最新值：事件回调不把整个 rhythm 对象拖进依赖。
    if (on && !useApp.getState().rhythm.running) {
      const ok = await confirm({
        title: "开始音乐律动？",
        body: "开始后键盘灯由系统输出回环接管，固件灯效暂时让出；停止或退出应用会发送 0x26 交还。暂停只冻结灯光，停止才交还固件。",
        confirmLabel: "开始律动",
      });
      if (!ok) {
        return;
      }
    }
    await setRhythm(on);
  }

  return (
    <div className="flex w-60 shrink-0 flex-col gap-2" data-testid="rhythm-live">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs text-ink-2">实时状态</span>
        <Badge tone={rhythm.running ? (rhythm.paused ? "warning" : "success") : "neutral"}>
          {rhythm.paused ? "已暂停" : rhythm.running ? "运行中" : "已停止"}
        </Badge>
      </div>
      <Spectrum compact levels={rhythm.levels} />
      <div className="num text-xs text-ink-2" data-testid="rhythm-stats">
        {rhythm.error
          ? rhythm.error
          : rhythm.running
            ? `${rhythm.fps.toFixed(1)} fps · ${rhythm.packets_per_second.toFixed(0)} 包/s · 累计 ${rhythm.frames_total.toLocaleString("zh-CN")} 帧${rhythm.paused ? "（已暂停，键盘保留最后一帧）" : ""}`
            : "启动后由系统输出回环驱动 21 段频谱；静音时 0 包/s"}
      </div>
      <div className="flex items-center gap-2">
        <Switch
          checked={rhythm.running}
          onChange={(checked) => {
            void toggleRhythm(checked);
          }}
          label="音乐律动"
          showLabel={false}
          disabled={busy || (!rhythm.running && !deviceReady)}
          testId="rhythm-switch"
        />
        <Button
          size="sm"
          variant="ghost"
          disabled={!rhythm.running}
          data-testid="rhythm-pause"
          onClick={() => {
            void (rhythm.paused ? resumeRhythm() : pauseRhythm());
          }}
        >
          {rhythm.paused ? "继续" : "暂停"}
        </Button>
        <Button
          size="sm"
          variant="subtle"
          disabled={!rhythm.running}
          data-testid="rhythm-stop"
          onClick={() => {
            void setRhythm(false);
          }}
        >
          停止
        </Button>
      </div>
    </div>
  );
}
