import { Button, Group, Modal, Text } from "@mantine/core";

import { useConfirm } from "../store/app";
import { WriteWarning } from "./WriteWarning";

/** 全局确认框：写设备前必须经过它（含官方页面占用提示）。 */
export function ConfirmDialog() {
  const { pending, settle } = useConfirm();
  if (!pending) {
    return null;
  }
  return (
    <Modal
      opened
      onClose={() => {
        settle(false);
      }}
      title={pending.title}
      centered
      size="md"
    >
      <Text size="sm" style={{ whiteSpace: "pre-wrap", lineHeight: 1.7 }}>
        {pending.body}
      </Text>
      <WriteWarning />
      <Group justify="flex-end" mt="lg">
        <Button
          variant="default"
          data-testid="confirm-cancel"
          onClick={() => {
            settle(false);
          }}
        >
          取消
        </Button>
        <Button
          color={pending.danger ? "red" : "teal"}
          data-testid="confirm-ok"
          onClick={() => {
            settle(true);
          }}
        >
          {pending.confirmLabel ?? "确认"}
        </Button>
      </Group>
    </Modal>
  );
}
