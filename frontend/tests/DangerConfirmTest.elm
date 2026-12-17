module DangerConfirmTest exposing (resetSuite, suite)

import Expect
import Test exposing (Test, describe, test)
import Time
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Danger(..), Msg(..))
import View.DangerConfirm exposing (dangerAction, dangerModal)
import View.Board exposing (resetMatchButton)
import View.Bracket exposing (resetBracketButton)
import View.List exposing (tournamentRow)
import View.Pools exposing (resetTournamentButton)


springCup : Types.Summary
springCup =
    { id = "t-1", name = "Coupe de printemps", phase = "Draft", createdAt = 0 }


suite : Test
suite =
    describe "destructive actions ask for confirmation"
        [ test "the ✕ of a tournament asks before deleting it" <|
            \_ ->
                tournamentRow Time.utc springCup
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "✕" ] ]
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger (DeleteTournamentDanger springCup))
        , test "the confirmation names the tournament to delete" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "Coupe de printemps" ]
        , test "nothing is shown when no action awaits confirmation" <|
            \_ ->
                dangerModal Nothing
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "confirming runs the action" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.class "danger" ]
                    |> Event.simulate Event.click
                    |> Event.expect ConfirmDanger
        , test "cancelling drops the action" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "Annuler" ] ]
                    |> Event.simulate Event.click
                    |> Event.expect CancelDanger
        , test "a confirmed deletion deletes that tournament" <|
            \_ ->
                dangerAction (DeleteTournamentDanger springCup)
                    |> Expect.equal (DeleteTournament "t-1")
        ]


resetSuite : Test
resetSuite =
    describe "resets ask for confirmation"
        [ test "resetting the tournament asks first" <|
            \_ ->
                resetTournamentButton
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger ResetTournamentDanger)
        , test "resetting the bracket asks first" <|
            \_ ->
                resetBracketButton
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger ResetBracketDanger)
        , test "resetting a match asks first" <|
            \_ ->
                resetMatchButton "m-7"
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger (ResetMatchDanger "m-7"))
        , test "a confirmed tournament reset resets the tournament" <|
            \_ ->
                dangerAction ResetTournamentDanger
                    |> Expect.equal ResetTournament
        , test "a confirmed bracket reset resets the bracket" <|
            \_ ->
                dangerAction ResetBracketDanger
                    |> Expect.equal ResetBracket
        , test "a confirmed match reset resets that match" <|
            \_ ->
                dangerAction (ResetMatchDanger "m-7")
                    |> Expect.equal (ResetMatch "m-7")
        , test "the tournament reset warns that every score is lost" <|
            \_ ->
                dangerModal (Just ResetTournamentDanger)
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "tous les scores" ]
        ]
