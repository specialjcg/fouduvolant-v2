module CloseCourtButtonTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Danger(..), Msg(..))
import View.Board exposing (closeCourtButton)
import View.DangerConfirm exposing (dangerAction)


suite : Test
suite =
    describe "closeCourtButton"
        [ test "is offered during the pools when another court remains" <|
            \_ ->
                closeCourtButton { phase = "PoolPhase", courtCount = 2 } ( 1, "c2" )
                    |> Query.fromHtml
                    |> Query.has [ Selector.tag "button" ]
        , test "is not offered for the last court" <|
            \_ ->
                closeCourtButton { phase = "PoolPhase", courtCount = 1 } ( 0, "c1" )
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "is not offered during the preparation" <|
            \_ ->
                closeCourtButton { phase = "Draft", courtCount = 3 } ( 0, "c1" )
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "asks for confirmation before closing" <|
            \_ ->
                closeCourtButton { phase = "BracketPhase", courtCount = 2 } ( 1, "c2" )
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger (CloseCourtDanger "c2" 2))
        , test "confirming closes that court" <|
            \_ ->
                dangerAction (CloseCourtDanger "c2" 2)
                    |> Expect.equal (CloseCourt "c2")
        ]
