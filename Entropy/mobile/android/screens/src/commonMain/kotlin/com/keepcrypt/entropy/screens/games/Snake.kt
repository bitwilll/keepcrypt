package com.keepcrypt.entropy.screens.games

// Snake (tasks/todo.md, M5b; Q61; docs/mobile-apps.md, step 6), the waiting screen's game: pi/app's
// games/snake.rs, rule for rule, as the iPhone's Games/Snake.swift. A round is a value that holds its board
// and nothing else: it reaches no pool, keeps no time and shows nothing derived from the pool. Its food's
// bytes come from the function the caller hands in.
//
// - A round starts with the snake three cells long in the middle row, heading right, and one food. Each
//   move takes the head one cell; eating the food makes the snake one cell longer, and new food is placed.
// - Hitting the wall or the snake's own body ends the round, and the board stays as it was. A head may move
//   into the cell the tail leaves. A steer back into the snake's neck is ignored.
// - Food is placed by rejection sampling over the free cells (fed): a byte below 252 (14 x 18) gives a
//   coordinate, its value mod 18, row first, then column; a byte of 252 or more is skipped, and a cell the
//   snake holds is drawn again. So every free cell is equally likely. A board with no free cell gets no
//   food, and the round ends.

/** The board's side, in cells. */
const val SNAKE_CELLS = 18

/** The Pi's pace: one cell a step 4 tick. */
const val SNAKE_MOVE_MILLIS = 100L

/** Bytes a draw gives. */
internal const val SNAKE_DRAW = 32

/** Bytes below this give a coordinate (the largest multiple of 18 up to 256); the rest are skipped, so every coordinate is equally likely. */
internal const val SNAKE_ACCEPTED_BELOW = 256 / SNAKE_CELLS * SNAKE_CELLS

/** One cell of the board. */
enum class SnakeTile { Empty, Food, Snake }

/** Where the snake heads. */
enum class SnakeHeading {
    Up, Down, Left, Right;

    internal val reverse: SnakeHeading
        get() = when (this) {
            Up -> Down
            Down -> Up
            Left -> Right
            Right -> Left
        }
}

/** A cell of the board, from its top left. */
data class SnakeCell(val row: Int, val column: Int) {
    /** The cell next to it towards heading; past the board's edge, the wall. */
    internal fun next(heading: SnakeHeading): SnakeCell = when (heading) {
        SnakeHeading.Up -> SnakeCell(row - 1, column)
        SnakeHeading.Down -> SnakeCell(row + 1, column)
        SnakeHeading.Left -> SnakeCell(row, column - 1)
        SnakeHeading.Right -> SnakeCell(row, column + 1)
    }

    internal val inside: Boolean get() = row in 0 until SNAKE_CELLS && column in 0 until SNAKE_CELLS
}

/** Where a round's bytes come from: SNAKE_DRAW each call, or null for none. */
typealias SnakeBytes = () -> ByteArray?

/** One round: the snake's cells (tail first, head last), the food, where it heads, the heading its next move takes, and whether it has ended. */
class Snake internal constructor(
    internal val body: List<SnakeCell>,
    internal val heading: SnakeHeading,
    internal val turn: SnakeHeading = heading,
    internal val food: SnakeCell? = null,
    val over: Boolean = false,
) {
    /** What the board shows at row, column. */
    fun tile(row: Int, column: Int): SnakeTile {
        val cell = SnakeCell(row, column)
        return when {
            cell == food -> SnakeTile.Food
            cell in body -> SnakeTile.Snake
            else -> SnakeTile.Empty
        }
    }

    /** Steers the next move, unless it points back into the snake's neck. */
    fun steered(to: SnakeHeading): Snake = if (to == heading.reverse) this else Snake(body, heading, to, food, over)

    /**
     * The round one cell on: the head moves, the tail follows unless the food was eaten, and new food is
     * placed with bytes. A wall or the body ends the round instead. Nothing moves once it has ended. Null
     * when bytes gave none: the round cannot go on.
     */
    fun moved(bytes: SnakeBytes): Snake? {
        if (over) return this
        val next = body.last().next(turn)
        // The body, other than the tail that moves away.
        if (!next.inside || (next in body && next != body.first())) return Snake(body, turn, turn, food, over = true)
        if (next != food) return Snake(body.drop(1) + next, turn, turn, food)
        return Snake(body + next, turn).fed(bytes)
    }

    /** The round with food on a free cell, by rejection sampling over bytes (the file's comment), or ended when no cell is free; null when bytes gave none. */
    internal fun fed(bytes: SnakeBytes): Snake? {
        if (body.size >= SNAKE_CELLS * SNAKE_CELLS) return Snake(body, heading, turn, over = true)
        val taken = body.toSet()
        // A row waiting for its column; -1 for none.
        var row = -1
        while (true) {
            val drawn = bytes()
            if (drawn == null || drawn.size != SNAKE_DRAW) return null
            for (byte in drawn) {
                val value = byte.toInt() and 0xFF
                if (value >= SNAKE_ACCEPTED_BELOW) continue
                val coordinate = value % SNAKE_CELLS
                if (row < 0) {
                    row = coordinate
                    continue
                }
                val cell = SnakeCell(row, coordinate)
                row = -1
                if (cell !in taken) return Snake(body, heading, turn, cell)
            }
        }
    }

    companion object {
        /** The columns a round's snake starts on, its head last, in the middle row. */
        private val START = 3..5

        /** A new round, its first food placed with bytes; null when they gave none. */
        fun round(bytes: SnakeBytes): Snake? = Snake(START.map { SnakeCell(SNAKE_CELLS / 2, it) }, SnakeHeading.Right).fed(bytes)
    }
}
