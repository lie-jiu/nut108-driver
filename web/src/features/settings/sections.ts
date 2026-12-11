/** 设置抽屉分区。方案 / 设备 / 刷机从模式列表迁入这里。 */
export type SettingsSection =
  | "general"
  | "startup"
  | "profiles"
  | "device"
  | "flash"
  | "about"
  | "license";

export const SETTINGS_SECTIONS: Array<{
  key: SettingsSection;
  label: string;
  hint: string;
}> = [
  { key: "general", label: "通用设置", hint: "视图与交互" },
  { key: "startup", label: "开机自启", hint: "启动行为" },
  { key: "profiles", label: "方案", hint: "保存 / 应用 / 备份" },
  { key: "device", label: "设备", hint: "休眠与灯色预览" },
  { key: "flash", label: "刷机", hint: "固件升级与 DFU" },
  { key: "about", label: "关于", hint: "版本与致谢" },
  { key: "license", label: "开源使用说明", hint: "许可与条款" },
];
