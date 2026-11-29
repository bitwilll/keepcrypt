package com.keepcrypt.entropy.screens.games

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Snake's rules (M5b): pi/app's games/snake.rs tests, one for one, on the same boards and bytes. */
class SnakeTest {
    /** A source that serves list, then 255 (always skipped) to the draw's end; a second draw fails the test. */
    private fun fixed(vararg list: Int): SnakeBytes {
        var served = false
        return {
            assertFalse(served, "only one draw of fixed bytes")
            served = true
            assertTrue(list.size <= SNAKE_DRAW)
            ByteArray(SNAKE_DRAW) { if (it < list.size) list[it].toByte() else 255.toByte() }
        }
    }

    private fun at(row: Int, column: Int) = SnakeCell(row, column)

    private val all = List(SNAKE_CELLS * SNAKE_CELLS) { SnakeCell(it / SNAKE_CELLS, it % SNAKE_CELLS) }

    /** The cells holding tile, row by row. */
    private fun cells(snake: Snake, tile: SnakeTile): List<SnakeCell> = all.filter { snake.tile(it.row, it.column) == tile }

    private fun board(snake: Snake): List<SnakeTile> = all.map { snake.tile(it.row, it.column) }

    private fun round(vararg list: Int): Snake = assertNotNull(Snake.round(fixed(*list)), "a round")

    private fun step(snake: Snake, bytes: SnakeBytes = fixed()): Snake = assertNotNull(snake.moved(bytes), "a step")

    @Test
    fun aRoundStartsThreeCellsLongInTheMiddleRowWithOneFood() {
        val snake = round(0, 0)
        assertEquals(listOf(at(9, 3), at(9, 4), at(9, 5)), cells(snake, SnakeTile.Snake))
        assertEquals(listOf(at(0, 0)), cells(snake, SnakeTile.Food))
        assertEquals(at(9, 5), snake.body.last())
        assertFalse(snake.over)
    }

    @Test
    fun tenThousandPlacementsLandOnFreeCells() {
        // Boards whose first n cells, row by row, are the snake: from 1 to 320 of the 324. Each placement is
        // offered every cell once, from a cell of its own on, each cell as 4 bytes: a skipped byte, the row and
        // the column as one of their 14 accepted values, and another skipped byte.
        fun byte(coordinate: Int, lap: Int) = (coordinate + SNAKE_CELLS * (lap % 14)).toByte()
        for (placement in 0 until 10_000) {
            val taken = all.take(1 + placement % 320)
            var cell = placement
            val walk: SnakeBytes = {
                val draw = ByteArray(SNAKE_DRAW)
                for (four in 0 until SNAKE_DRAW step 4) {
                    val offered = all[cell % all.size]
                    draw[four] = (252 + cell % 4).toByte()
                    draw[four + 1] = byte(offered.row, placement)
                    draw[four + 2] = byte(offered.column, placement / 14)
                    draw[four + 3] = 255.toByte()
                    cell += 1
                }
                assertTrue(cell < placement + 2 * all.size, "a free cell is found")
                draw
            }
            val snake = assertNotNull(Snake(taken, SnakeHeading.Right).fed(walk), "placed")
            val held = taken.toSet()
            val free = (placement until placement + all.size).map { all[it % all.size] }.first { it !in held }
            assertEquals(free, snake.food, "the first free cell offered")
            assertEquals(taken, snake.body)
            assertFalse(snake.over)
        }
    }

    @Test
    fun rejectionSkipsOutOfRangeBytesAndTakenCells() {
        assertEquals(252, SNAKE_ACCEPTED_BELOW)
        // 252 and 255 are skipped; 251 is 17 (251 mod 18).
        assertEquals(at(3, 17), round(252, 3, 255, 251).food)
        // (9, 4) is the snake's: drawn again.
        assertEquals(at(2, 2), round(9, 4, 2, 2).food)
        // A board with no free cell gets no food, and the round ends, with no draw.
        val full = assertNotNull(Snake(all, SnakeHeading.Right).fed { null })
        assertTrue(full.over)
        assertNull(full.food)
    }

    @Test
    fun aCoordinateWaitsForItsColumnAcrossTwoDraws() {
        val draws = ArrayDeque(listOf(listOf(9, 4, 7), listOf(6)))
        val snake = Snake.round { draws.removeFirst().let { draw -> ByteArray(SNAKE_DRAW) { if (it < draw.size) draw[it].toByte() else 255.toByte() } } }
        assertEquals(at(7, 6), assertNotNull(snake).food)
        assertTrue(draws.isEmpty())
    }

    @Test
    fun theSnakeGrowsOnFoodAndNewFoodIsPlaced() {
        // The first food right in front of the head; the next one at (0, 0).
        val fed = step(round(9, 6), fixed(0, 0))
        assertEquals(listOf(at(9, 3), at(9, 4), at(9, 5), at(9, 6)), cells(fed, SnakeTile.Snake))
        assertEquals(listOf(at(0, 0)), cells(fed, SnakeTile.Food))
        // Without food it keeps its length.
        assertEquals(listOf(at(9, 4), at(9, 5), at(9, 6), at(9, 7)), cells(step(fed), SnakeTile.Snake))
    }

    @Test
    fun aWallEndsTheRoundAndTheBoardStays() {
        var snake = round(0, 0)
        // From column 5 to column 17, the last before the wall.
        repeat(12) { snake = step(snake) }
        assertFalse(snake.over)
        val before = board(snake)
        snake = step(snake)
        assertTrue(snake.over)
        assertEquals(before, board(snake))
        // Once over, nothing moves, and nothing is drawn.
        snake = assertNotNull(snake.steered(SnakeHeading.Up).moved { null })
        assertEquals(before, board(snake))
    }

    @Test
    fun everyWallEndsTheRound() {
        // Two cells heading for each wall, the head one cell from it.
        val last = SNAKE_CELLS - 1
        for ((body, heading) in listOf(
            listOf(at(2, 5), at(1, 5)) to SnakeHeading.Up,
            listOf(at(last - 2, 5), at(last - 1, 5)) to SnakeHeading.Down,
            listOf(at(9, 2), at(9, 1)) to SnakeHeading.Left,
            listOf(at(9, last - 2), at(9, last - 1)) to SnakeHeading.Right,
        )) {
            val there = step(Snake(body, heading))
            assertFalse(there.over, "$heading: up to the wall")
            val after = step(there)
            assertTrue(after.over, "$heading: the wall")
            assertEquals(board(there), board(after), "$heading: the board stays")
        }
    }

    @Test
    fun theBodyEndsTheRoundButTheTailMovesAway() {
        // Five cells along row 9, then up, left and down into the body.
        var snake = Snake((3..7).map { at(9, it) }, SnakeHeading.Right)
        for (heading in listOf(SnakeHeading.Up, SnakeHeading.Left, SnakeHeading.Down)) {
            assertFalse(snake.over)
            snake = step(snake.steered(heading))
        }
        assertTrue(snake.over)
        assertEquals(at(8, 6), snake.body.last())
        // Four cells in a square: the head moves into the cell the tail leaves.
        val square = step(Snake(listOf(at(9, 5), at(9, 6), at(8, 6), at(8, 5)), SnakeHeading.Left).steered(SnakeHeading.Down))
        assertFalse(square.over)
        assertEquals(at(9, 5), square.body.last())
        assertEquals(4, cells(square, SnakeTile.Snake).size)
    }

    @Test
    fun aSteerIntoTheNeckIsIgnored() {
        var snake = step(round(0, 0).steered(SnakeHeading.Left))
        assertEquals(at(9, 6), snake.body.last())
        snake = step(snake.steered(SnakeHeading.Down))
        assertEquals(at(10, 6), snake.body.last())
    }

    @Test
    fun aSecondSteerBeforeAStepCannotTurnIntoTheNeck() {
        // Heading right, Up then Left before one step: Left points back into the neck, so it is ignored.
        val snake = step(round(0, 0).steered(SnakeHeading.Up).steered(SnakeHeading.Left))
        assertEquals(at(8, 5), snake.body.last())
        assertFalse(snake.over)
    }

    @Test
    fun noBytesOrTheWrongNumberOfThemEndTheGame() {
        for (none in listOf<ByteArray?>(null, ByteArray(0), ByteArray(SNAKE_DRAW - 1), ByteArray(SNAKE_DRAW + 1))) {
            assertNull(Snake.round { none })
            assertNull(round(9, 6).moved { none })
        }
    }
}
