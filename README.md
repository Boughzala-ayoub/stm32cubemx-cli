# stm32cubemx-cli

Tell your AI what STM32 project you want. It sets everything in your STM32CubeMX window, generates the code and compiles it.

This is a command, `stm32mx`, and a skill that teaches it to your AI. There is no MCP server, so it also works where MCP is not allowed. It works with every AI tool that can run a command: Claude Code, Codex, Cursor, VS Code Copilot, Gemini CLI and others.

![CubeMX while the AI works in it](assets/window.png)

While the AI works, the CubeMX window has a red frame, a label with the current step and a small red pointer. **Your own mouse and keyboard stay free.** The window can be behind your other windows. If you click or type inside it, the AI waits until you are done.

## Install

Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Boughzala-ayoub/stm32cubemx-cli/main/install.ps1 | iex
```

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/Boughzala-ayoub/stm32cubemx-cli/main/install.sh | sh
```

It puts one program on your computer and the skill into `~/.claude/skills` and `~/.agents/skills`, where the AI tools look for skills. Then start a new session in your AI tool.

With Rust you can build it yourself: `cargo install --git https://github.com/Boughzala-ayoub/stm32cubemx-cli`, then `stm32mx install`.

You need:

- STM32CubeMX 6. `stm32mx doctor` tells you if it was found.
- For the compile check: CMake, Ninja and arm-none-eabi-gcc. ST's STM32CubeCLT has all three.
- The firmware package of your chip family. CubeMX offers the download, and the AI asks you first.

## Use

Ask in your own words:

> Make a project for the STM32U575ZIT6Q: a sensor node that sleeps and wakes every 10 seconds, LPUART1 on PC0 and PC1 at 9600 baud, a wake button on PC13, 48 MHz. Save it in C:/work/node.

The AI writes one plan and runs it:

```
new STM32U575ZIT6Q; trustzone=off
PWR: Power Regulator=SMPS
pin PC1=LPUART1_TX
pin PC0=LPUART1_RX
LPUART1: Mode=Asynchronous; Baud Rate=9600
pin PC13=GPIO_EXTI13; edge=falling; pull=up; label=WAKE_BTN
irq EXTI13
clock source=PLL; hclk=48
save C:/work/node/node.ioc
build
```

You can write and run such a plan without an AI too: `stm32mx run plan.txt`.

## What it does when something goes wrong

- It checks every pin of the plan against ST's own files before the first click. A pin or function that your chip does not have comes back at once, with the pins that have it.
- It reads back every setting after the click. A setting that did not arrive is tried up to three times, the last time after leaving and opening the page again.
- What still fails is tried once more after the rest of the plan, because some settings only exist after others.
- It checks the saved .ioc against the plan and repeats what is missing. CubeMX sometimes drops an interrupt that was ticked.
- If CubeMX loses track of its own pages, it opens the saved project again and checks every line.
- CubeMX 6.18 has a fault that can freeze it for ever after you type a clock frequency: two of its threads wait for each other. The helper sees this and frees them, and your unsaved work stays.
- If CubeMX crashes, it starts it again and repeats the work. If it hangs for 3 minutes, it does the same, but asks you first when the project is yours.
- What helped is kept for the next project on your computer, in one folder that `stm32mx doctor` reads.
- The job is finished when the compiler says 0 errors and 0 warnings.
- A clean build can still do nothing on the board. So it also reads the generated code for defaults of CubeMX that hardly ever work: an SPI that sends 4 bits, an ADC that waits for a timer that never triggers it, DMA that the peripheral does not use, a pin interrupt that is not switched on. The AI gets the line that corrects each one.

## What it asks you

Firmware downloads, licences, sign-ins, updates, and every CubeMX question that your request does not answer. Your answers go into a small log beside the project, `.stm32cubemx_decisions.json`. A project that was yours before gets a backup copy before the first change.

## How it works

`stm32mx` starts CubeMX with a small Java helper inside, or adds the helper to a CubeMX that is already open. The helper reads the window (buttons, lists, tables) and gives it mouse and key events directly, so nothing goes through your real mouse. It listens only on your own computer, on 127.0.0.1, and only to commands with a random key that is new for each start. Nothing is sent to the internet. ST's files are not changed.

The source of the helper is in [src/java](src/java). The test robot compiles it again and compares it with the one in the program.

## Tested

On Windows 11 with STM32CubeMX 6.18.0: complete projects for STM32U5, F4, G4 and H7, with real runs in the real window. Only the U5 projects were compiled too, because the test PC has no other firmware package. **Linux and macOS are not tried with a real CubeMX yet.** The program is written for them and its own tests run there, so please report what you see.

Pins work on LQFP, QFN, BGA, WLCSP, TSSOP and SO8 packages. On nine chips, one or two of each kind, all 834 pins were opened in the real window, and each list was the one in ST's files. A few modules in an LGA package have no `pin` lines yet, only the peripheral's own settings.

This is not a product of STMicroelectronics. STM32 and STM32CubeMX are trademarks of STMicroelectronics.

MIT licence. The older version as an MCP server: [stm32cubemx-mcp](https://github.com/Boughzala-ayoub/stm32cubemx-mcp).
