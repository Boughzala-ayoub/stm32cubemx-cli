# stm32cubemx-cli

Tell your AI what STM32 project you want. It sets everything in your STM32CubeMX window, generates the code and compiles it. Your own mouse and keyboard stay free while it works.

https://github.com/user-attachments/assets/22f34a2b-581a-4275-b416-df43ab2a99d4

One prompt, 4 minutes 13 seconds, compiled with 0 errors and 0 warnings. This is a real Claude Code session and a real CubeMX. The fast parts have a label, and a script moves the mouse and types in VS Code, in place of a person. The project from the video is in [`examples/DroneFC`](examples/DroneFC).

**[Download the video](https://github.com/Boughzala-ayoub/stm32cubemx-cli/releases/latest/download/stm32mx-demo.mp4)** (MP4, 11 MB)

## Install

Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Boughzala-ayoub/stm32cubemx-cli/main/install.ps1 | iex
```

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/Boughzala-ayoub/stm32cubemx-cli/main/install.sh | sh
```

Then start a new session in your AI tool and ask for a project. This is the prompt from the video:

> Make a drone flight controller on the STM32U575ZIT6Q: IMU, GPS, radio receiver, 4 motors, battery monitor and USB. Compile it.

You get two things: the command `stm32mx`, and a skill that teaches it to your AI. The skill goes into `~/.claude/skills` and `~/.agents/skills`, where AI tools look for skills. There is no MCP server, so this also works where MCP is not allowed. An AI tool that does not read those folders can use it too, if it can run commands: tell it to read `~/.agents/skills/stm32cubemx/SKILL.md`.

### What you need

- [STM32CubeMX](https://www.st.com/en/development-tools/stm32cubemx.html) 6.
- For the compile step, CMake, Ninja and arm-none-eabi-gcc. ST's STM32CubeCLT has all three.
- The firmware package of your chip family. CubeMX offers the download, and the AI asks you first.

`stm32mx doctor` shows what it found on your computer and what is missing.

To update, run the install command again. To remove it, delete the program (`%LOCALAPPDATA%\Programs\stm32mx` on Windows, `~/.local/bin/stm32mx` elsewhere) and the `stm32cubemx` folder in both skill folders.

With Rust you can build it yourself: `cargo install --git https://github.com/Boughzala-ayoub/stm32cubemx-cli`, then `stm32mx install`.

## You can keep working

![VS Code lies on top of CubeMX. The AI types a pin label behind it.](assets/behind.png)

The AI gives its clicks and keys to the CubeMX window only. In the video, the real mouse made 29 clicks and the real keyboard 571 key presses, all in place of the person. The AI made none.

- CubeMX can stay behind your other windows. It does not come to the front.
- A red frame, a label with the current step and a small red pointer show where the AI is.
- If you click or type in CubeMX yourself, the AI waits until you have done nothing there for 2 seconds.

## What the AI writes

The AI writes the whole job as one short plan and runs it. This is a part of the [plan from the video](examples/DroneFC/plan.txt):

```text
new STM32U575ZIT6Q; trustzone=off; mpu=no
pin PA4=GPIO_Output; label=IMU_CS; level=High; speed=High
SPI1: Mode=Full-Duplex Master; Data Size=8 Bits; Prescaler=16
USART2: Mode=Asynchronous; Baud Rate=9600
dma USART2_RX
irq USART2 global interrupt; priority=8
clock pll=HSI; source=PLL; sysclk=160; hclk=160
save C:/work/DroneFC/DroneFC.ioc
build
```

The names are the ones you see in CubeMX. The lines can be in any order. You can write such a plan yourself and run it without an AI:

```sh
stm32mx run plan.txt
```

The video project has this inside:

| Part | Pins | Setup |
|---|---|---|
| IMU | SPI1 on PA5, PA6, PA7, chip select PA4, interrupt PB0 | 10 Mbit/s, DMA |
| GPS | USART2 on PA2, PA3 | 9600 baud, DMA receive |
| Radio receiver | USART3 on PD8, PD9 | 420000 baud, DMA receive |
| 4 motors | TIM3 on PC6, PC7, PC8, PC9 | 400 Hz PWM, starts at 1000 µs |
| Battery | ADC1 on PC0 (voltage), PC1 (current) | 14 bits, long sampling time |
| USB | PA11, PA12 | Full-speed device |

That is the hardware setup, the part CubeMX makes. The flight code is still yours to write, and the project was not run on a board.

## What it does when something goes wrong

- It checks every pin of the plan against ST's own files before the first click. A pin or function that your chip does not have comes back at once, with the pins that have it. In the video, the first plan used PC4, which this chip does not have. The AI moved the signal to PB0 before anything was clicked.
- It reads back every setting after the click. A setting that did not arrive is tried up to three times, the last time after leaving and opening the page again.
- What still fails is tried once more after the rest of the plan, because some settings only exist after others.
- It compares every line of the plan with the saved .ioc and repeats what is missing: pins, modes, parameters, DMA, interrupts, tasks and the clock. CubeMX sometimes drops an interrupt that was ticked. A few settings leave no clear trace in the file, and the answer names those.
- It calculates the real SPI, UART, CAN and PWM rates from the saved clock. When it cannot be sure of a rate, it says "unknown".
- If CubeMX shows its Home page, it goes back to the open project.
- If CubeMX loses track of its own pages, it opens the saved project again and checks every line.
- CubeMX 6.18 has a fault that can freeze it for ever after you type a clock frequency: two of its threads wait for each other. The helper sees this and frees them, and your unsaved work stays.
- If CubeMX crashes, it starts it again and repeats the work. If it hangs for 3 minutes, it does the same, but asks you first when the project is yours.
- What helped is kept for the next project on your computer, in one folder that `stm32mx doctor` reads.
- The job is finished when the compiler says 0 errors and 0 warnings.
- A clean build can still do nothing on the board. So it also reads the generated code for defaults of CubeMX that hardly ever work: an SPI that sends 4 bits, an ADC that waits for a timer that never triggers it, DMA that the peripheral does not use, a pin interrupt that is not switched on. In the .ioc it looks for an SPI left at its fastest rate, a baud rate that the clock cannot give, a CAN rate that no bus uses, USB without 48 MHz, interrupts that FreeRTOS cannot hold back, and a data cache together with DMA. The AI gets the way to correct each one.

## What it asks you

Firmware downloads, licences, sign-ins, updates, and every CubeMX question that your request does not answer. Your answers go into a small log beside the project, `.stm32cubemx_decisions.json`. A project that was yours before gets a backup copy before the first change.

## Commands

| Command | What it does |
|---|---|
| `stm32mx run plan.txt` | Does a plan. Starts CubeMX if it is not open. |
| `stm32mx run continue` | Goes on with a plan that is not finished. |
| `stm32mx open board.ioc` | Opens a project. |
| `stm32mx check board.ioc plan.txt` | Compares a saved project with a plan, and shows its real rates and what looks wrong. Without a plan it shows only the rates and what looks wrong. It opens and changes nothing. |
| `stm32mx status` | Shows the open project, what is left and any open question. |
| `stm32mx answer "<choice>" --question <id> --words "<your words>"` | Answers an open question. |
| `stm32mx doctor` | Shows what is installed and what it has learned. |

`stm32mx help` lists the rest: looking at the window, single clicks, keys and screenshots. [`SKILL.md`](skill/SKILL.md) has every kind of line a plan can hold.

## How it works

`stm32mx` starts CubeMX with a small Java helper inside, or adds the helper to a CubeMX that is already open. The helper reads the window (buttons, lists, tables) and gives it mouse and key events directly, so nothing goes through your real mouse. It listens only on your own computer, on 127.0.0.1, and only to commands with a random key that is new for each start. Nothing is sent to the internet. ST's files are not changed.

The source of the helper is in [src/java](src/java). The test robot compiles it again and compares it with the one in the program.

## Tested

On Windows 11 with STM32CubeMX 6.18.0, in the real window:

| Chip family | Complete projects | Compiled |
|---|---|---|
| STM32U5 | yes | yes, 0 errors and 0 warnings |
| STM32F4 | yes | yes, 0 errors and 0 warnings (F429 and F446) |
| STM32G4, H7 | yes | no, the test PC does not have their firmware packages |

**Nobody has tried it on Linux or macOS with a real CubeMX yet.** The program is written for both, and its own tests pass there. If you try it, please [open an issue](https://github.com/Boughzala-ayoub/stm32cubemx-cli/issues) and say what happened.

Pins work on LQFP, QFN, BGA, WLCSP, TSSOP and SO8 packages. On nine chips, one or two of each kind, all 834 pins were opened in the real window, and each list was the one in ST's files. A few modules in an LGA package have no `pin` lines yet, only the peripheral's own settings.

The comparison with the saved file was tried on 552 board projects of ST, turned back into plan lines. Of about 45,900 lines, right and wrong ones, it called none wrongly and left 2% open. The large security tables of a few chips were not part of this. All 101 SPI rates were the ones that CubeMX had noted.

## Licence

MIT. This is not a product of STMicroelectronics. STM32 and STM32CubeMX are trademarks of STMicroelectronics.

The older version, for apps that use MCP: [stm32cubemx-mcp](https://github.com/Boughzala-ayoub/stm32cubemx-mcp).
