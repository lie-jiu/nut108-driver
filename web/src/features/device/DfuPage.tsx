import { useEffect, type ReactNode } from "react";

import { useApp } from "../../store/app";
import { DfuPanel } from "./DfuPanel";

/** 引导里的一条：标题 + 正文（正文可含强调）。 */
function Step({
  index,
  title,
  children,
}: {
  index: string;
  title: string;
  children?: ReactNode;
}) {
  return (
    <li className="flex gap-2">
      <span className="num mt-px shrink-0 text-faint">{index}</span>
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-ink-2">{title}</span>
        {children === undefined ? null : (
          <span className="text-xs leading-relaxed text-faint">{children}</span>
        )}
      </div>
    </li>
  );
}

/** 教程里的一节：标题 + 内容，左侧一条细引导线，读起来是一条顺序流。 */
function GuideSection({
  title,
  testId,
  children,
}: {
  title: string;
  testId?: string;
  children: ReactNode;
}) {
  return (
    <section
      className="flex flex-col gap-1.5 border-l border-stroke pl-3"
      {...(testId ? { "data-testid": testId } : {})}
    >
      <h3 className="text-sm text-ink">{title}</h3>
      {children}
    </section>
  );
}

/**
 * 刷机（DFU）独立页。
 *
 * 从「设备」上下文的最后一行拆出来：刷机是低频、高风险、必须按步骤做的动作，
 * 挤在配置坞里既放不下引导，也容易和日常的休眠/灯色写入混在一起。
 *
 * 版式是「左教程、右操作」：左边按顺序读完就知道怎么进 DFU、为什么 Windows 认不出、
 * 怎么退出与自检；右边只有当前状态和三个可点的动作，视线不用来回跳。
 * 右列在宽屏吸附（sticky），滚教程时按钮不会跑出屏幕。
 */
export function DfuPage({ embedded = false }: { embedded?: boolean }) {
  // DFU 的"要不要绑驱动"是唯一分平台的一步：Windows 要 Zadig 绑 WinUSB，
  // Linux 免驱动（只要 udev 规则里的 usb 那条在）。拿 platform 切这一段，
  // 旧后端没有该字段时按 Windows 呈现，与 0.3.x 一致。
  const onLinux = useApp((state) => state.platform) === "linux";

  // 独立页面时配置坞是卸载状态，`--toast-offset` 会停在上一页的坞高上；
  // 迁进设置抽屉后 Toast 由底栏自己的坞高驱动，不再需要这段收尾。
  useEffect(() => {
    if (embedded) {
      return;
    }
    const root = document.documentElement;
    root.style.setProperty("--toast-offset", "16px");
  }, [embedded]);

  return (
    <div className="min-h-0 flex-1 overflow-y-auto" data-testid="dfu-page">
      <div className="mx-auto flex w-full max-w-[var(--shell-max)] flex-col gap-4 px-[var(--gutter-x)] pt-4 pb-16">
        <header className="flex flex-col gap-1">
          <h2 className="font-brand text-base text-ink">刷机（DFU）</h2>
          <p className="max-w-[70ch] text-xs text-ink-2">
            两条路都走程序内置固件，不需要选文件、不需要手抄 SHA-256。刷写只覆盖应用区，
            键位与灯效留在 EEPROM，但跨大版本升级仍可能被重置。左边按顺序读完再动手。
          </p>
        </header>

        <div className="flex flex-col gap-4 xl:flex-row xl:items-start">
          {/* 左：教程。限制行宽 —— 12px 正文超过 ~62 字就难读，剩余空间留给两列之间的呼吸 */}
          <div className="flex min-w-0 max-w-[760px] flex-1 flex-col gap-4">
            <section
              className="flex flex-col gap-1.5 rounded-sm border border-stroke bg-surface-1 px-3 py-2.5"
              data-testid="dfu-prep"
            >
              <h3 className="text-sm text-ink">⓪ 刷之前先做两步（回滚全靠它）</h3>
              <ul className="flex list-none flex-col gap-1 pl-0 text-xs leading-relaxed text-faint">
                <li>
                  ① 备份键位：先从托盘退出守护进程，再用 CLI{" "}
                  <span className="num">nut108 keymap dump --out keymap.json</span>
                  存一份 5 层键位（需要时用 <span className="num">nut108 keymap apply</span>{" "}
                  写回）。
                </li>
                <li>
                  ② 整片备份 flash：右侧「高级选项 → 备份整片 flash」。它是唯一能把键盘
                  <b className="text-ink-2">原样</b>
                  刷回来的东西，自定义固件出事时只能靠它。
                </li>
              </ul>
            </section>

            <GuideSection title="① 进入 DFU（四步）" testId="dfu-guide">
              <ol
                className="flex list-none flex-col gap-2 pl-0 text-xs"
                data-testid="dfu-guide-enter"
              >
                <Step index="1" title="USB 有线接上，模式开关拨到「有线」档。">
                  2.4G / 蓝牙下没有 raw HID 通道，进不了 bootloader。
                </Step>
                <Step index="2" title="键盘保持连着，直接按 Fn + 右 Shift + Esc。">
                  这一步是热键，不是上电复位：不用拔线、不用断电、不用重新插。
                  单按 Esc 无效（部分批次才支持裸 Esc）。
                </Step>
                <Step index="3" title="灯全灭、键盘不再出字＝已进 bootloader。">
                  bootloader 不点灯，这不是刷坏了；此时应用模式徽章会变成「不在」。
                </Step>
                <Step index="4" title="状态徽章变「DFU 已就绪」，按钮自动可点。">
                  每 2.5 s 自动枚举一次，不用点「重新检测」。
                </Step>
              </ol>
            </GuideSection>

            {onLinux ? (
              <GuideSection title="② Linux 免驱动，但需要 udev 规则" testId="dfu-guide-linux">
                <p className="text-xs leading-relaxed text-faint">
                  DFU 模式下键盘是 <span className="num">342D:DFA0</span>，走纯 usbfs，
                  <span className="text-ink-2">不需要 Zadig、不需要绑 WinUSB</span>
                  ——那是 Windows 独有的麻烦。用 <code>lsusb | grep 342d</code> 能看到
                  <span className="num"> 342d:dfa0 </span>就说明进对了。
                </p>
                <p className="text-xs leading-relaxed text-faint">
                  唯一的前提是 udev 规则里的 usb 那一条（
                  <code>/usr/lib/udev/rules.d/70-nut108.rules</code>）：deb / rpm 装包时已随包
                  安装，AppImage 或源码运行需要自己装一次。
                </p>
                <p className="text-xs leading-relaxed text-faint">
                  状态一直是「未检测到」而不是报权限错误，多半是规则装完没生效：跑一次
                  <code> sudo udevadm control --reload &amp;&amp; sudo udevadm trigger --subsystem-match=usb</code>
                  ，再拔插一次键盘。
                </p>
              </GuideSection>
            ) : (
              <GuideSection title="② Windows 不会自动认这台 DFU 键盘" testId="dfu-guide-win">
                <p className="text-xs leading-relaxed text-faint">
                  DFU 模式下键盘是 <span className="num">342D:DFA0</span>：没有 HID 接口、
                  没有标准 DFU 描述符，Windows 也没有自带驱动。设备管理器里出现「未知设备」、
                  黄色感叹号、错误代码 10 / 28 或「设备描述符请求失败」都是
                  <span className="text-ink-2">正常现象</span>
                  ——不代表键盘坏了，也不代表没进 DFU。
                </p>
                <p className="text-xs leading-relaxed text-faint">
                  程序不走系统驱动，直接走 WinUSB，所以要用 Zadig 绑一次：
                  <span className="text-ink-2">
                    Options → List All Devices → 选「WB Device in DFU Mode (342D DFA0)」→
                    驱动选 WinUSB → Install Driver
                  </span>
                  。
                </p>
                <p className="text-xs leading-relaxed text-faint">
                  必须核对 PID：绑成 <span className="num">342D:E554</span>（键盘本体）会让应用模式失效。
                  绑定按设备实例记录，换 USB 口或换机器可能要重绑。
                </p>
              </GuideSection>
            )}

            <GuideSection title="③ 退出与收尾" testId="dfu-guide-exit">
              <ul className="flex list-none flex-col gap-1.5 pl-0 text-xs leading-relaxed text-faint">
                <li>
                  刷完会自动复位回应用模式；没回来就先点右侧高级选项里的「复位到应用模式」，
                  再不行拔线重插。
                </li>
                <li>
                  半路想退出（只是来看看、不刷了）：模式开关拨到 OFF 再拨回有线，等于断电重启，
                  灯亮回应用模式即恢复。
                </li>
                <li>
                  官方网页驱动（WebHID）、VIA 网页与本项目的 CLI 不要同时开着——两边同时写会互相覆盖。
                </li>
              </ul>
            </GuideSection>

            <GuideSection title="④ 刷完自检" testId="dfu-guide-check">
              <ul className="flex list-none flex-col gap-1.5 pl-0 text-xs leading-relaxed text-faint">
                <li>
                  顶栏连接徽章回到「USB 有线」，<span className="num">nut108 probe</span> 能握手。
                </li>
                <li>
                  键位 diff 应为 0；重点看 layer 1 row 2 col 8 有没有被重置成
                  <span className="num"> 0x0001</span>。
                </li>
              </ul>
            </GuideSection>
          </div>

          {/* 右：操作 */}
          <aside
            className="flex w-full shrink-0 flex-col gap-3 xl:sticky xl:top-4 xl:ml-auto xl:w-[428px]"
            aria-label="刷机操作"
          >
            <DfuPanel />
            <p className="rounded-sm border-l-2 border-warning bg-surface-1 px-2.5 py-1.5 text-xs leading-relaxed text-ink-2">
              刷写期间不要拔线、不要切到别的应用抢设备；中途失败请重进 DFU 再刷一次，
              或从「高级选项」恢复整片备份。
            </p>
          </aside>
        </div>
      </div>
    </div>
  );
}
