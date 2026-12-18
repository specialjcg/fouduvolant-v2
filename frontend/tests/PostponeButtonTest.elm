module PostponeButtonTest exposing (suite)

import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.Board exposing (postponeButton)


suite : Test
suite =
    describe "postponeButton"
        [ test "is labelled Reporter" <|
            \_ ->
                postponeButton "m1"
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "Reporter" ]
        , test "sends the match to the back of the queue" <|
            \_ ->
                postponeButton "m1"
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (PostponeMatch "m1")
        ]
