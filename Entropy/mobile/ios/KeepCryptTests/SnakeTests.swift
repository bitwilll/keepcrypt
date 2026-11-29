// Snake's rules (tasks/todo.md, M5b; Q61): pi/app's games/snake.rs's tests, ported one for one, so the two
// games stay one. The Pi's keys that steer nothing have no counterpart here. No slot is used.

import XCTest

final class SnakeTests: XCTestCase {
    /// A source that serves list, then fills the rest of that draw with 255 (always skipped); a later draw
    /// fails the test.
    private func fixed(_ list: [UInt8], line: UInt = #line) -> Snake.Bytes {
        var served = false
        return {
            XCTAssertFalse(served, "only one draw of fixed bytes", line: line)
            if served { return .discarded }
            served = true
            return .done(list + [UInt8](repeating: 255, count: Wire.gameLength - list.count))
        }
    }

    /// No draw at all.
    private func none(line: UInt = #line) -> Snake.Bytes {
        {
            XCTFail("a draw", line: line)
            return .discarded
        }
    }

    private func at(_ row: Int, _ column: Int) -> SnakeCell { SnakeCell(row: row, column: column) }

    /// The cells holding tile.
    private func cells(_ snake: Snake, _ tile: SnakeTile) -> [SnakeCell] {
        all.filter { snake.board[$0.row][$0.column] == tile }
    }

    private let all = (0..<Snake.cells).flatMap { row in (0..<Snake.cells).map { SnakeCell(row: row, column: $0) } }

    private func round(_ list: [UInt8]) throws -> Snake { try done(Snake.round(fixed(list)), "a round") }

    private func move(_ snake: inout Snake, _ bytes: Snake.Bytes) throws { snake = try done(snake.moved(bytes), "a move") }

    func testARoundStartsThreeCellsLongInTheMiddleRowWithOneFood() throws {
        let snake = try round([0, 0])
        XCTAssertEqual(cells(snake, .snake), [at(9, 3), at(9, 4), at(9, 5)])
        XCTAssertEqual(cells(snake, .food), [at(0, 0)])
        XCTAssertEqual(snake.body.last, at(9, 5))
        XCTAssertFalse(snake.over)
        XCTAssertEqual(Snake.cells, 18)
        XCTAssertEqual(Snake.acceptedBelow, 252)
        XCTAssertEqual(Snake.secondsPerMove, 0.1, "the Pi's tick")
    }

    /// Boards whose first n cells, row by row, are the snake, each placement offered every cell once from a
    /// cell of its own on, each cell as 4 bytes: a skipped byte, the row and the column as one of their 14
    /// accepted values, and another skipped byte.
    func testTenThousandPlacementsLandOnFreeCells() throws {
        func byte(_ coordinate: Int, _ lap: Int) -> UInt8 { UInt8(coordinate + Snake.cells * (lap % 14)) }
        for placement in 0..<10_000 {
            let taken = 1 + placement % 320
            let held = Set(all[..<taken])
            var cell = placement
            let snake = try done(Snake(laid: Array(all[..<taken]), heading: .right).fed {
                var draw: [UInt8] = []
                for _ in 0..<(Wire.gameLength / 4) {
                    let offered = self.all[cell % self.all.count]
                    draw += [UInt8(252 + cell % 4), byte(offered.row, placement), byte(offered.column, placement / 14), 255]
                    cell += 1
                }
                return cell < placement + 2 * self.all.count ? .done(draw) : .discarded
            }, "placed")
            let food = cells(snake, .food)
            var first = placement
            while held.contains(all[first % all.count]) { first += 1 }
            // The first free cell offered: every skipped byte and taken cell was passed over.
            if food != [all[first % all.count]] || cells(snake, .snake).count != taken || snake.over {
                XCTFail("placement \(placement): \(food)")
                return
            }
        }
    }

    func testRejectionSkipsOutOfRangeBytesAndTakenCells() throws {
        // 252 and 255 are skipped; 251 is 17 (251 mod 18).
        XCTAssertEqual(cells(try round([252, 3, 255, 251]), .food), [at(3, 17)])
        // (9, 4) is the snake's: drawn again.
        XCTAssertEqual(cells(try round([9, 4, 2, 2]), .food), [at(2, 2)])
        // A row at the end of one draw waits for its column in the next.
        var draws = 0
        let across = try done(Snake.round {
            draws += 1
            return .done([UInt8](repeating: 255, count: 31) + [5])
        }, "a round")
        XCTAssertEqual(draws, 2)
        XCTAssertEqual(cells(across, .food), [at(5, 5)])
        // A board with no free cell gets no food, and the round ends.
        let full = try done(Snake(laid: all, heading: .right).fed(none()), "no draw")
        XCTAssertTrue(full.over)
        XCTAssertEqual(cells(full, .food), [])
    }

    func testTheSnakeGrowsOnFoodAndNewFoodIsPlaced() throws {
        // The first food right in front of the head; the next one at (0, 0).
        var snake = try round([9, 6])
        try move(&snake, fixed([0, 0]))
        XCTAssertEqual(cells(snake, .snake), [at(9, 3), at(9, 4), at(9, 5), at(9, 6)])
        XCTAssertEqual(cells(snake, .food), [at(0, 0)])
        // Without food it keeps its length.
        try move(&snake, none())
        XCTAssertEqual(cells(snake, .snake), [at(9, 4), at(9, 5), at(9, 6), at(9, 7)])
    }

    func testAWallEndsTheRoundAndTheBoardStays() throws {
        var snake = try round([0, 0])
        // From column 5 to column 17, the last before the wall.
        for _ in 0..<12 { try move(&snake, none()) }
        XCTAssertFalse(snake.over)
        let board = snake.board
        try move(&snake, none())
        XCTAssertTrue(snake.over)
        XCTAssertEqual(snake.board, board)
        // Once over, nothing moves.
        snake.steer(.up)
        try move(&snake, none())
        XCTAssertEqual(snake.board, board)
    }

    func testEveryWallEndsTheRound() throws {
        // Two cells heading for each wall, the head one cell from it.
        let last = Snake.cells - 1
        let laid: [([SnakeCell], SnakeHeading)] = [
            ([at(2, 5), at(1, 5)], .up), ([at(last - 2, 5), at(last - 1, 5)], .down),
            ([at(9, 2), at(9, 1)], .left), ([at(9, last - 2), at(9, last - 1)], .right),
        ]
        for (body, heading) in laid {
            var snake = Snake(laid: body, heading: heading)
            try move(&snake, none())
            XCTAssertFalse(snake.over, "\(heading): up to the wall")
            let board = snake.board
            try move(&snake, none())
            XCTAssertTrue(snake.over, "\(heading): the wall")
            XCTAssertEqual(snake.board, board, "\(heading): the board stays")
        }
    }

    func testTheBodyEndsTheRoundButTheTailMovesAway() throws {
        // Five cells along row 9, then up, left and down into the body.
        var snake = Snake(laid: (3...7).map { at(9, $0) }, heading: .right)
        for heading in [SnakeHeading.up, .left, .down] {
            XCTAssertFalse(snake.over)
            snake.steer(heading)
            try move(&snake, none())
        }
        XCTAssertTrue(snake.over)
        XCTAssertEqual(snake.body.last, at(8, 6))
        // Four cells in a square: the head moves into the cell the tail leaves.
        var square = Snake(laid: [at(9, 5), at(9, 6), at(8, 6), at(8, 5)], heading: .left)
        square.steer(.down)
        try move(&square, none())
        XCTAssertFalse(square.over)
        XCTAssertEqual(square.body.last, at(9, 5))
        XCTAssertEqual(cells(square, .snake).count, 4)
    }

    func testASteerIntoTheNeckIsIgnored() throws {
        var snake = try round([0, 0])
        snake.steer(.left)
        try move(&snake, none())
        XCTAssertEqual(snake.body.last, at(9, 6))
        snake.steer(.down)
        try move(&snake, none())
        XCTAssertEqual(snake.body.last, at(10, 6))
    }

    func testASecondSteerBeforeAMoveCannotTurnIntoTheNeck() throws {
        // Heading right, Up then Left before one move: Left points back into the neck, so it is ignored.
        var snake = try round([0, 0])
        snake.steer(.up)
        snake.steer(.left)
        try move(&snake, none())
        XCTAssertEqual(snake.body.last, at(8, 5))
        XCTAssertFalse(snake.over)
    }

    /// The swipe's rule, SnakeScreen.kt's swipeHeading.
    func testASwipeSteersTheLongerWayOnceFarEnough() {
        let swipes: [(Double, Double, SnakeHeading?)] = [
            (23, -23, nil), (24, 0, .right), (-24, 5, .left), (0, 24, .down), (3, -24, .up), (30, 30, .right), (-30, 31, .down),
        ]
        for (x, y, heading) in swipes {
            XCTAssertEqual(SnakeHeading.swiped(x: x, y: y, far: 24), heading, "\(x), \(y)")
        }
    }

    func testASourceErrorIsPassedOn() throws {
        let failing: Snake.Bytes = { .halted(.entropySource) }
        XCTAssertEqual(haltReason(Snake.round(failing)), .entropySource)
        let snake = try round([9, 6])
        XCTAssertEqual(haltReason(snake.moved(failing)), .entropySource)
        guard case .discarded = snake.moved({ .discarded }) else { return XCTFail("a discard") }
        XCTAssertEqual(refusal(snake.moved { .refused(.tooLong) }), .tooLong)
    }
}
