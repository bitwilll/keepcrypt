package com.keepcrypt.entropy.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.keepcrypt.entropy.screens.games.SNAKE_CELLS
import com.keepcrypt.entropy.screens.games.SNAKE_MOVE_MILLIS
import com.keepcrypt.entropy.screens.games.Snake
import com.keepcrypt.entropy.screens.games.SnakeCell
import com.keepcrypt.entropy.screens.games.SnakeHeading
import kotlin.math.abs
import kotlinx.coroutines.delay

// Snake's screen (tasks/todo.md, M5b; docs/mobile-apps.md, step 6), opened from Device entropy's "Play while
// you wait" and Public: the board, steered by a swipe on it or by four buttons, "Play again" once a round has
// ended, and "Leave", which goes back to Device entropy. It draws the model's round and hands on its presses;
// the model moves the round on the ticks this screen gives it.

/** Device entropy's button that opens Snake (the Pi's step 4). */
const val PLAY_SNAKE = "Play while you wait"

/** The board's name for TalkBack: fixed text. */
const val SNAKE_BOARD = "Snake board"

const val SNAKE_ROUND_OVER = "Round over."

/** A heading's button label, and its test tag. */
fun steerLabel(heading: SnakeHeading): String = heading.name

fun steerTag(heading: SnakeHeading): String = "snake_" + heading.name.lowercase()

/** The snake's colour, the Pi's green. */
private val SNAKE_COLOUR = Color(0xFF009E73)

/** The board's largest share of the screen's height, so that it and the buttons fit a small phone together. */
private const val BOARD_SHARE = 0.4f

/** The kit's margins beside the board. */
private val MARGINS = 48.dp

/** How far a swipe on the board goes before it steers. */
private val SWIPE = 24.dp

@Composable
fun SnakeScreen(
    state: UiState,
    testRegistry: Boolean,
    onTick: () -> Unit,
    onSteer: (SnakeHeading) -> Unit,
    onAgain: () -> Unit,
    onLeave: () -> Unit,
) {
    val snake = state.snake ?: return
    val tick by rememberUpdatedState(onTick)
    LaunchedEffect(Unit) {
        while (true) {
            delay(SNAKE_MOVE_MILLIS)
            tick()
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val side = minOf(maxWidth - MARGINS, maxHeight * BOARD_SHARE)
        KitScreen(
            screenId(Screen.Snake),
            testRegistry,
            actions = {
                Steers(SnakeHeading.Up, SnakeHeading.Down, !snake.over, onSteer)
                Steers(SnakeHeading.Left, SnakeHeading.Right, !snake.over, onSteer)
                KitPair("Leave", "Play again") {
                    KitButton("Leave", "snake_leave", onClick = onLeave)
                    KitButton("Play again", "snake_again", enabled = snake.over, onClick = onAgain)
                }
            },
        ) {
            Heading("Snake")
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { Board(snake, side, onSteer) }
            if (snake.over) KitText(SNAKE_ROUND_OVER, tag = "snake_over", live = true)
        }
    }
}

/** Two headings' buttons, side by side. */
@Composable
private fun Steers(first: SnakeHeading, second: SnakeHeading, enabled: Boolean, onSteer: (SnakeHeading) -> Unit) {
    KitPair(steerLabel(first), steerLabel(second)) {
        for (heading in listOf(first, second)) KitButton(steerLabel(heading), steerTag(heading), enabled) { onSteer(heading) }
    }
}

/** The board: an edge, and the snake and the food as blocks inset in their cells (the Pi's drawing). */
@Composable
private fun Board(snake: Snake, side: Dp, onSteer: (SnakeHeading) -> Unit) {
    val steer by rememberUpdatedState(onSteer)
    Canvas(
        Modifier
            .size(side)
            .border(1.dp, KitColors.muted)
            .pointerInput(Unit) {
                var moved = Offset.Zero
                detectDragGestures(onDragStart = { moved = Offset.Zero }) { change, by ->
                    change.consume()
                    moved += by
                    val heading = swipeHeading(moved.x, moved.y, SWIPE.toPx())
                    if (heading != null) {
                        moved = Offset.Zero
                        steer(heading)
                    }
                }
            }
            .semantics {
                role = Role.Image
                contentDescription = SNAKE_BOARD
            }
            .testTag("snake_board"),
    ) {
        val cell = size.width / SNAKE_CELLS
        fun block(at: SnakeCell, colour: Color) {
            drawRect(colour, Offset(at.column * cell + 1, at.row * cell + 1), Size(cell - 2, cell - 2))
        }
        for (at in snake.body) block(at, SNAKE_COLOUR)
        val food = snake.food
        if (food != null) block(food, KitColors.warning)
    }
}

/** Where a swipe of x, y steers: the longer way, once it is at least far; null before. */
internal fun swipeHeading(x: Float, y: Float, far: Float): SnakeHeading? = when {
    abs(x) < far && abs(y) < far -> null
    abs(x) >= abs(y) -> if (x > 0) SnakeHeading.Right else SnakeHeading.Left
    else -> if (y > 0) SnakeHeading.Down else SnakeHeading.Up
}
