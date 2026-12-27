---
name: stm32cubemx
description: "Create or change STM32 projects in STM32CubeMX with the stm32mx command, which works in the visible CubeMX window: pins, peripherals, clock tree, DMA, interrupts, FreeRTOS, TrustZone, code generation and a compile check. Use when the user wants an STM32 project or an .ioc file made, changed or checked, or CubeMX operated."
---

# STM32CubeMX

The command is `{{STM32MX}}`, written `stm32mx` below. In PowerShell, put `& ` in front of a quoted path.

You write the whole job as one text plan. `stm32mx` starts CubeMX if needed, does every line with clicks in its window, reads each one back, and tries again what fails. The user's own mouse and keyboard stay free, and a red frame shows them that you are at work.

## Steps

1. **Write the plan** to a file, in the syntax below. Finished when every pin, peripheral, value and frequency the user named has its line, and the last two lines are `save` and `build`. Choose what the user left open, and tell them at the end. TrustZone on or off (U5, H5, L5) and the folder are worth one question before you start, if the user has not said.
2. **Run it** and give your shell a limit of 10 minutes: `stm32mx run plan.txt --seconds 400`. If your shell stops commands earlier, use `--seconds 60` and go on with `stm32mx run continue`. A command that was cut off loses nothing.
3. **Do what `next` says** until the answer has no `next`:
   - `not_done` gives the reason for each line, with the names that are on offer. Correct those lines and send only them, then the `save` and `build` lines.
   - "Nothing was clicked" in `next` means that this chip does not have a pin or a pin function of your plan. The reason names the pins that do. Ask the user when they named the pin themselves, then send the whole plan again.
   - `needs_user_decision` is a question for the user. Show them the question, the evidence and the choices. When they have replied: `stm32mx answer "<choice>" --question <question_id> --words "<what they wrote>"`. The words go into the project's decision log, so they must be the user's own.
   - `known_traps` are tested fixes for this chip. Follow them.
4. **Compare `rates` with the request.** They are the clock and the SPI, UART, CAN and PWM rates that the saved file really gives. Correct a prescaler or period that gives another rate than the user wants. `stm32mx` has already compared each line of the plan with the saved file: `not_done` has what differs. Look up the lines under `not_verified` in `saved_file_says`, and name to the user those that it does not show either.
5. **Clear `doubts`**: settings that compile but hardly ever work on the board, such as an SPI that sends 4 bits or a CAN bus at 5 Mbit/s. Send the line that each one names, then `save` and `build` again. Leave one as it is only when the request asks for it.
6. **Finished** when `build` says 0 errors and 0 warnings and no doubt is left without a reason. Tell the user the path of the .ioc, the pins, the clock, the build result, and what you chose for them. If a compiler or the firmware package is missing, say that the project is not compiled.

## Plan

One line for each thing, in any order: `stm32mx` sorts them. Names and values are the ones CubeMX shows. A clear part of the text is enough, and a wrong name comes back with the right ones, so there is no need to look around first. Sending a line again is safe.

```
new STM32U575ZIT6Q; trustzone=off; mpu=no
RCC: High Speed Clock (HSE)=Crystal/Ceramic Resonator
SYS: Debug=Serial Wire; Timebase Source=TIM6
PWR: Power Regulator=SMPS
ICACHE: Mode=1-way
pin PA5=GPIO_Output; label=LED; level=High; pull=up; speed=High
pin PC13=GPIO_EXTI13; edge=falling; pull=up; label=BUTTON
pin PB8=I2C1_SCL
USART2: Mode=Asynchronous; Baud Rate=57600; Word Length=9 Bits; Parity=Even
TIM3: Clock Source=Internal Clock; Channel1=PWM Generation CH1; Prescaler=83; Counter Period=999; Pulse=500
ADC1: IN1=IN1 Single-ended; Number Of Conversion=2; Rank 2 > Channel=Channel 2
SPI1: Mode=Full-Duplex Master; Data Size=8 Bits; Clock Phase (CPHA)=2 Edge
CAN1: Activated=on; Prescaler=6
FREERTOS: Interface=CMSIS_V2; TOTAL_HEAP_SIZE=32768
task commTask; priority=High; stack=512; entry=StartCommTask
queue rxQueue; size=32; item=uint16_t
dma USART2_RX; Mode=Circular; Priority=High
irq USART2 global interrupt; priority=5
irq EXTI13
clock hse=8; pll=HSE; source=PLL; sysclk=160; hclk=160; rtc=LSE
toolchain CMake
save C:/work/demo/demo.ioc
build
```

- `new` takes the full part number. To change a project, start with `open C:/work/demo/demo.ioc` instead; the first change makes a backup beside it.
- `save` is always `<Name>/<Name>.ioc`. A new project needs a new name.
- Give a `pin` line to every pin the user named. Without one CubeMX picks the pin itself.
- `Section > Name` picks one of several rows with the same name: `PWM Generation Channel 2 > Pulse=500`. The same goes for a rank: `ADC_Injected_ConversionMode > Rank 1 > Sampling Time=20 Cycles`.
- `dma` also works on chips with GPDMA (U5, H5). Each request takes the lowest free channel of GPDMA1, and direction, memory increment and interrupt are set for you. Add `Direction=Memory To Peripheral` for a timer that the memory feeds, and `Data Width=...` for more than a byte. More settings of a channel: `GPDMA1: CH0 > Transaction Mode=...`.
- For memory-to-memory GPDMA use `dma SoftWare`; peripheral clock muxes can be set on a `clock` line, e.g. `clock lptim1=LSE; fdcan=PLLQ`.
- `build` generates the code, compiles it and lists every error and warning. `generate` only makes the code. The compile check needs CMake, which is the default toolchain.
- With TrustZone, add `context=secure` or `context=non-secure` to peripheral, pin and irq lines.
- `practice on` is for when the user has said that this is a throwaway project and you may answer for them. It also needs a folder called `practice`. Ordinary CubeMX questions are then answered and logged as your choice. Send it in the first plan after each start of CubeMX: it cannot be switched on while a question is open.
- `lesson when=<pattern of the failure>; trap=<what went wrong>; fix=<what worked>; proof=<KEY=VALUE from the saved .ioc>` keeps a fix for all later sessions. Send one when you beat a failure that was not in `known_traps`.

## Check a project without changing it

`stm32mx check C:/work/demo/demo.ioc plan.txt` compares a saved project with a plan and gives `differs`, `not_verified`, `rates` and `doubts`. Without the plan it gives the last two. It needs no CubeMX window. The status is `ok` only when nothing differs and no doubt is left.

## The user decides

Downloading a firmware package, a licence, a sign-in, a CubeMX update, or replacing a file always comes back as a question. Wait for the reply. If the user clicks the answer in the CubeMX window, `stm32mx run continue` goes on.

## By hand

For what a plan cannot do:

```
stm32mx look baud               numbered list of what is on screen with these words; --tables for tables
stm32mx click 12                the number from the last look, or a text: click "GENERATE CODE"
stm32mx type "text"             stm32mx keys ctrl+s
stm32mx shot window.png         a picture of the window
```

Then `look` again to see that it worked, and `stm32mx run "save <path>" build` to finish.

## When it does not run

`stm32mx doctor` says what is missing: CubeMX, the compiler, the firmware packages. `stm32mx status` shows the open project, an open question and what is left of the plan. Let `stm32mx` start CubeMX: one that the user started also works, unless it answers that CubeMX does not let the helper in.
