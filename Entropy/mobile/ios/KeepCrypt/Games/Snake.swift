// Snake (tasks/todo.md, M5b; Q61; docs/mobile-apps.md, step 6), the waiting screen's game: pi/app's
// games/snake.rs, rule for rule. Pure: a round is a value that holds its board and nothing else, with no
// handle on the pool or anything else, and shows nothing derived from the pool. Its food's bytes come
// from the closure the caller hands in, 32 at a time: in the app Core's game call, a read of the phone's
// random source of its own, which serves the game alone (rule 1). Food is drawn with no modulo bias.
//
// - A round starts with the snake three cells long in the middle row, heading right, and one food. Each
//   move takes the head one cell; eating the food makes the snake one cell longer, and new food is placed.
// - Hitting the wall or the snake's own body ends the round, and the board stays as it was. A head may move
//   into the cell the tail leaves. A steer back into the snake's neck is ignored.
// - Food is placed by rejection sampling over the free cells (placeFood): a byte below 252 (14 x 18) gives
//   a coordinate, its value mod 18, row first, then column; a byte of 252 or more is skipped, and a cell the
//   snake holds is drawn again. So every free cell is equally likely. A board with no free cell gets no
//   food, and the round ends.

/// One cell of the board.
enum SnakeTile {
    case empty, snake, food
}

/// Where the snake heads.
enum SnakeHeading: CaseIterable {
    case up, down, left, right

    var reverse: SnakeHeading {
        switch self {
        case .up: return .down
        case .down: return .up
        case .left: return .right
        case .right: return .left
        }
    }

    /// Where a swipe of x, y steers: the longer way, once it is at least far; nil before.
    static func swiped(x: Double, y: Double, far: Double) -> SnakeHeading? {
        if abs(x) < far, abs(y) < far { return nil }
        if abs(x) >= abs(y) { return x > 0 ? .right : .left }
        return y > 0 ? .down : .up
    }
}

/// A cell of the board, from its top left.
struct SnakeCell: Hashable {
    let row: Int
    let column: Int

    /// The cell next to it towards heading; past the board's edge, the wall.
    func next(_ heading: SnakeHeading) -> SnakeCell {
        switch heading {
        case .up: return SnakeCell(row: row - 1, column: column)
        case .down: return SnakeCell(row: row + 1, column: column)
        case .left: return SnakeCell(row: row, column: column - 1)
        case .right: return SnakeCell(row: row, column: column + 1)
        }
    }

    /// On the board.
    var inside: Bool { (0..<Snake.cells).contains(row) && (0..<Snake.cells).contains(column) }
}

/// One round: the board, the snake's cells and where it heads.
struct Snake {
    /// The board's side, in cells.
    static let cells = 18
    /// A move every tenth of a second, the Pi's tick.
    static let secondsPerMove = 0.1
    /// Bytes below this give a coordinate (the largest multiple of 18 up to 256); the rest are skipped, so
    /// every coordinate is equally likely.
    static let acceptedBelow = 256 / cells * cells

    /// Where a round's bytes come from: 32 each call, or the reply that says there are none.
    typealias Bytes = () -> Reply<[UInt8]>

    /// The board, row by row.
    private(set) var board: [[SnakeTile]]
    /// The snake's cells, tail first, head last.
    private(set) var body: [SnakeCell]
    private var heading: SnakeHeading
    /// The heading the next move takes.
    private var turn: SnakeHeading
    /// The round has ended.
    private(set) var over = false

    /// A snake laid on these cells, tail first, with no food.
    init(laid body: [SnakeCell], heading: SnakeHeading) {
        board = [[SnakeTile]](repeating: [SnakeTile](repeating: .empty, count: Snake.cells), count: Snake.cells)
        self.body = body
        self.heading = heading
        turn = heading
        for cell in body {
            board[cell.row][cell.column] = .snake
        }
    }

    /// A new round, its first food placed with bytes.
    static func round(_ bytes: Bytes) -> Reply<Snake> {
        Snake(laid: (3...5).map { SnakeCell(row: cells / 2, column: $0) }, heading: .right).fed(bytes)
    }

    /// Steers the next move, unless it points back into the snake's neck.
    mutating func steer(_ turn: SnakeHeading) {
        if turn != heading.reverse { self.turn = turn }
    }

    /// The round one cell on: the head moves, the tail follows unless the food was eaten, and new food is
    /// placed with bytes. A wall or the body ends the round instead. Nothing moves once the round has ended.
    func moved(_ bytes: Bytes) -> Reply<Snake> {
        guard !over, let head = body.last else { return .done(self) }
        var next = self
        next.heading = turn
        let cell = head.next(turn)
        guard cell.inside, board[cell.row][cell.column] != .snake || cell == body.first else {
            next.over = true
            return .done(next)
        }
        let eats = board[cell.row][cell.column] == .food
        if !eats {
            let tail = next.body.removeFirst()
            next.board[tail.row][tail.column] = .empty
        }
        next.body.append(cell)
        next.board[cell.row][cell.column] = .snake
        return eats ? next.fed(bytes) : .done(next)
    }

    /// The round with food on a free cell, by rejection sampling over bytes (the file's comment), or ended
    /// when no cell is free; a reply that gives no bytes is passed on.
    func fed(_ bytes: Bytes) -> Reply<Snake> {
        var next = self
        if body.count >= Snake.cells * Snake.cells {
            next.over = true
            return .done(next)
        }
        // A row waiting for its column.
        var waiting: Int?
        while true {
            let drawn: [UInt8]
            switch bytes() {
            case .done(let given): drawn = given
            case .refused(let refusal): return .refused(refusal)
            case .discarded: return .discarded
            case .halted(let reason): return .halted(reason)
            }
            for byte in drawn where Int(byte) < Snake.acceptedBelow {
                let coordinate = Int(byte) % Snake.cells
                guard let row = waiting else {
                    waiting = coordinate
                    continue
                }
                waiting = nil
                if board[row][coordinate] == .empty {
                    next.board[row][coordinate] = .food
                    return .done(next)
                }
            }
        }
    }
}
