// Snake's screen (tasks/todo.md, M5b; docs/mobile-apps.md, step 6; Android's SnakeScreen.kt), opened from Device
// entropy and Public: the board, steered by a swipe on it or by four buttons, "Play again" once a round has
// ended, and "Leave", which goes back to Device entropy. It draws the round it is given and hands on its
// presses, as every screen does; the app's screens tick it.

import SwiftUI

struct SnakeScreen: View {
    let snake: Snake?
    let testRegistry: Bool
    let onSteer: (SnakeHeading) -> Void
    let onAgain: () -> Void
    let onLeave: () -> Void

    /// The board's largest share of the screen's height, so that it and the buttons fit a small phone together.
    private static let boardShare: CGFloat = 0.4
    /// The kit's margins beside the board.
    private static let margins: CGFloat = 48

    var body: some View {
        if let snake {
            GeometryReader { geometry in
                let side = max(0, min(geometry.size.width - Self.margins, geometry.size.height * Self.boardShare))
                KitScreen(Screen.snake.id, testRegistry: testRegistry) {
                    Heading(Screen.snake.title)
                    SnakeBoard(board: snake.board, onSteer: onSteer)
                        .frame(width: side, height: side)
                        .frame(maxWidth: .infinity)
                    if snake.over {
                        KitText(SnakeTexts.roundOver, id: "snake_over")
                    }
                } actions: {
                    steers(.up, .down, !snake.over)
                    steers(.left, .right, !snake.over)
                    KitPair(SnakeTexts.leave, SnakeTexts.again) {
                        KitButton(SnakeTexts.leave, id: "snake_leave", action: onLeave)
                        KitButton(SnakeTexts.again, id: "snake_again", enabled: snake.over, action: onAgain)
                    }
                }
            }
        }
    }

    /// Two headings' buttons, side by side.
    private func steers(_ first: SnakeHeading, _ second: SnakeHeading, _ enabled: Bool) -> some View {
        KitPair(SnakeTexts.steer(first), SnakeTexts.steer(second)) {
            ForEach([first, second], id: \.self) { heading in
                KitButton(SnakeTexts.steer(heading), id: "snake_" + SnakeTexts.steer(heading).lowercased(), enabled: enabled) {
                    onSteer(heading)
                }
            }
        }
    }
}

/// The board: an edge, and the snake and the food as blocks inset in their cells (the Pi's drawing). VoiceOver
/// is told its fixed name alone. A swipe on it steers, through the press gate, as a button's press goes.
struct SnakeBoard: View {
    let board: [[SnakeTile]]
    let onSteer: (SnakeHeading) -> Void

    /// The snake's colour, the Pi's green.
    private static let colour = Color(red: 0, green: 0x9E / 255, blue: 0x73 / 255)
    /// How far a swipe goes before it steers.
    private static let far: CGFloat = 24

    @Environment(\.pressGate) private var pressGate
    /// Where the swipe on the board last steered, or began.
    @State private var from: CGPoint?

    var body: some View {
        Canvas { context, size in
            let side = size.width / CGFloat(Snake.cells)
            for (row, tiles) in board.enumerated() {
                for (column, tile) in tiles.enumerated() where tile != .empty {
                    let cell = CGRect(x: CGFloat(column) * side, y: CGFloat(row) * side, width: side, height: side)
                    context.fill(
                        Path(cell.insetBy(dx: 1, dy: 1)), with: .color(tile == .food ? KitColors.warning : Self.colour))
                }
            }
        }
        .border(KitColors.muted)
        .contentShape(Rectangle())
        .highPriorityGesture(
            DragGesture(minimumDistance: 8)
                .onChanged { drag in
                    let start = from ?? drag.startLocation
                    let x = drag.location.x - start.x
                    let y = drag.location.y - start.y
                    guard let heading = SnakeHeading.swiped(x: x, y: y, far: Self.far) else { return }
                    from = drag.location
                    pressGate { onSteer(heading) }
                }
                .onEnded { _ in from = nil })
        .accessibilityElement()
        .accessibilityLabel(SnakeTexts.board)
        .spoken(.gameBoard)
        .accessibilityIdentifier("snake_board")
    }
}
