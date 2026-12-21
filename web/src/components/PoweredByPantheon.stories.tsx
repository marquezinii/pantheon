import type { Meta, StoryObj } from "@storybook/react-vite";
import { PoweredByPantheon } from "./PoweredByPantheon";

const meta = {
  title: "Components/PoweredByPantheon",
  component: PoweredByPantheon,
  tags: ["visual-snapshot"],
} satisfies Meta<typeof PoweredByPantheon>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
